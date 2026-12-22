"""Run against a disposable TEST_DATABASE_URL or an in-memory SQLite database."""
import json
import os
import secrets
import subprocess
from tempfile import TemporaryDirectory
from urllib.request import Request, urlopen
from urllib.error import HTTPError

root = TemporaryDirectory()
token = secrets.token_hex()
env = dict(os.environ, RUSTLE_HOME=root.name, RUSTLE_ROOT=root.name, RUSTLE_SITE_BIND="off", RUSTLE_BIND="127.0.0.1:0", RUSTLE_TOKEN=token)
env["DATABASE_URL"] = os.getenv("TEST_DATABASE_URL", "sqlite::memory:")
binary = os.getenv("RUSTLE_BIN", "target/debug/rustle")
server = subprocess.Popen([binary], env=env, stderr=subprocess.PIPE, text=True)


def call(path, status=200, data=None, method=None, auth=True):
    headers = {"Content-Type": "application/json"}
    if path.startswith("/admin") and auth:
        headers["Authorization"] = "Bearer " + token
    body = json.dumps(data).encode() if data else None
    try:
        response = urlopen(Request(base + path, body, headers, method=method), timeout=10)
    except HTTPError as e:
        response = e
    with response:
        assert response.status == status, (path, response.status, response.read())
        if path.startswith("/admin"):
            assert response.headers["Cache-Control"] == "no-store"
        if status == 200:
            return json.load(response)


try:
    line = server.stderr.readline()
    assert line.startswith("Rustle listening"), line
    base = line.split()[-1]
    post = "/posts/hello"
    edit = "/admin" + post
    draft = dict(title="سلام 🌱", body="two words", fields={"tags": ["test"]})
    call(edit, 401, draft, "PUT", False)
    call("/admin/posts/invalid_slug", 400, draft, "PUT")
    call(edit, 422, dict(draft, title=" "), "PUT")
    saved = call(edit, data=draft, method="PUT")
    assert saved["fields"] == {"words": 2, "tags": ["test"]}
    assert call(edit) == saved
    assert call("/admin/posts")[0]["slug"] == "hello"
    assert call("/posts") == []
    call(post, 404)
    live = call(edit, data=dict(draft, published=True), method="PUT")
    assert call(post) == live
    assert call("/posts")[0]["title"] == draft["title"]
    assert call("/posts?offset=1") == []
    page = call("/admin/pages/hello", data=dict(draft, published=True), method="PUT")
    assert call("/pages/hello") == page and "words" not in page["fields"]
    call(edit, data=draft, method="PUT")
    call(post, 404)
    call(edit, 204, method="DELETE")
    call(edit, 404, method="DELETE")
    call("/admin/pages/hello", 204, method="DELETE")
    print(env["DATABASE_URL"].split(":")[0], "passed")
finally:
    server.terminate()
    print(server.communicate()[1], end="")
    root.cleanup()
