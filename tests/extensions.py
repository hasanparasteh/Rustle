"""Runtime plugin and theme packages on a disposable Rustle instance."""
import io
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory
from urllib.request import Request, urlopen
from urllib.error import HTTPError
import zipfile

token = secrets.token_hex()
wasm = Path("target/wasm32-unknown-unknown/release/reading_time.wasm").read_bytes()
manifest = Path("plugins/ReadingTime/plugin.md").read_bytes()


def request(path, data=None, expected=200, file=None, admin=True):
    headers = {"Authorization": "Bearer " + token} if admin else {}
    method = "GET"
    body = None
    if data is not None:
        body = json.dumps(data).encode()
        headers["Content-Type"] = "application/json"
        method = "PUT"
    if file:
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for name, value in file.items():
                z.writestr(name, value)
        headers["Content-Type"] = "multipart/form-data; boundary=rustle"
        body = (b'--rustle\r\nContent-Disposition: form-data; name="file"; filename="upload.zip"\r\n'
                b'Content-Type: application/zip\r\n\r\n' + archive.getvalue() + b'\r\n--rustle--\r\n')
        method = "POST"
    try:
        response = urlopen(Request(url + path, body, headers, method=method), timeout=15)
    except HTTPError as e:
        response = e
    with response:
        assert response.status == expected, (path, response.status, response.read()[:300])
        if response.status == 200:
            return json.load(response)


def start():
    server = subprocess.Popen([os.getenv("RUSTLE_BIN", "target/debug/rustle")],
                              env=env, stderr=subprocess.PIPE, text=True)
    line = server.stderr.readline()
    assert line.startswith("Rustle listening"), line
    return server, line.split()[-1]


with TemporaryDirectory() as folder:
    env = dict(os.environ,RUSTLE_HOME=folder,RUSTLE_SITE_BIND="off",RUSTLE_TOKEN=token, RUSTLE_BIND="127.0.0.1:0",
               DATABASE_URL=f"sqlite://{folder}/test.db?mode=rwc", RUSTLE_ROOT=folder)
    server, url = start()
    try:
        plugin = {"ReadingTime/plugin.md": manifest, "ReadingTime/plugin.wasm": wasm}
        install = "/admin/packages/plugins"
        change = "/admin/plugins/ReadingTime"
        post = "/posts/before"
        assert request("/admin" + post, {"title": "Post", "body": "سلام " * 451,
                                         "published": True})["fields"]["words"] == 451
        request(install, file=plugin, expected=401, admin=False)
        request(install, file={"Broken/plugin.md": manifest, "Broken/plugin.wasm": b"no"}, expected=422)
        request(install, file={**plugin, "../outside": b"bad"}, expected=400)
        assert not (Path(folder) / "outside").exists()
        assert request(install, file=plugin)["hooks"] == ["content.after_read"]
        request(install, file=plugin, expected=409)
        assert "reading_minutes" not in request(post)["fields"]
        request(change, {"enabled": True}, expected=204)
        assert request(post)["fields"] == {"words":451, "reading_minutes":3}
        server.terminate()
        server.wait()
        server, url = start()
        assert request(post)["fields"]["reading_minutes"] == 3
        request(change, {"enabled":False}, expected=204)
        assert request(post)["fields"] == {"words":451}
        for name, dep in [("Svelte","svelte"),("Angular","@angular/core"),("Vue","vue"),("React","react"),("HTML",None)]:
            pkg = {"Asar" + name + "/theme.md":"name: Journal\nframework: Surprise",
                   "Asar" + name + "/dist/index.html":"{{content}}"}
            if dep:
                pkg["Asar" + name + "/package.json"] = json.dumps({"dependencies": {dep:"*"}})
            assert request("/admin/packages/themes", file=pkg)["framework"] == name
        print("Runtime plugin, restart, disable, upload checks and framework detection passed")
    finally:
        server.terminate()
        server.wait()
