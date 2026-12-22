"""Single-operator setup, login, session revocation and Authenticator checks."""
import base64
import hashlib
import hmac
import json
import os
import secrets
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen


def call(path="/auth", token=None, expected=200, method=None, extra=None, **payload):
    headers = {"Content-Type": "application/json"}
    headers.update(extra or {})
    if token:
        headers["Authorization"] = "Bearer " + token
    data = json.dumps(payload).encode() if payload else None
    try:
        response = urlopen(Request(url + path, data=data, headers=headers, method=method), timeout=30)
    except HTTPError as e:
        response = e
    with response:
        assert response.status == expected, (path, response.status, expected)
        if path == "/auth":
            assert response.headers["Cache-Control"] == "no-store"
        if response.status == 200 and response.headers.get_content_type()=="application/json":
            return json.load(response)


def otp(secret, step):
    key = base64.b32decode(secret)
    digest = hmac.new(key, step.to_bytes(8, "big"), hashlib.sha1).digest()
    index = digest[-1] & 15
    value = int.from_bytes(digest[index:index + 4], "big") & 0x7fffffff
    return f"{value % 1000000:06d}"


def start():
    server = subprocess.Popen([os.getenv("RUSTLE_BIN", "target/debug/rustle")],
                              env=env, stderr=subprocess.PIPE, text=True)
    line = server.stderr.readline()
    assert line.startswith("Rustle listening"), line
    return server, line.split()[-1]


api_token = secrets.token_hex()
password = secrets.token_urlsafe(24)
profile = {"username": "writer", "email": "editor@example.test"}
setup = dict(action="setup", password=password, profile=profile)
login = dict(action="login", identity="Writer", password=password)
with tempfile.TemporaryDirectory() as folder:
    database = os.path.join(folder, "account.db")
    env = dict(os.environ, RUSTLE_HOME=folder,RUSTLE_ROOT=folder,RUSTLE_SITE_BIND="off",
               RUSTLE_TOKEN=api_token, RUSTLE_BIND="127.0.0.1:0",
               DATABASE_URL=f"sqlite://{database}?mode=rwc",
               RUSTLE_PROXY_SECRET=secrets.token_urlsafe(32),
               RUSTLE_SSO_GROUPS=json.dumps({"proxy:reviewers":"viewer","proxy:writers":"editor"}))
    server, url = start()
    try:
        assert call()["setup"]
        call(expected=401, **setup)
        first = call(token=api_token, **setup)["token"]
        call(token=api_token, expected=401, **setup)
        call("/admin/posts", first)
        call("/admin/settings/account", api_token, 404)
        call("/settings/account", expected=404)
        call(expected=401, **dict(login, password="wrong"))
        other = call(**login)["token"]
        second = {"username":"reader", "email":"reader@example.test"}
        call(token=first, action="create", password=password, initial_password=password, role="viewer", profile=second)
        viewer = call(action="login", identity="reader", password=password)["token"]
        call("/admin/posts", viewer)
        call("/admin/posts/hello", viewer, 403, "PUT", title="Draft", body="Text")
        call("/admin/theme", viewer, 403, "PUT", name="react", ssr=True, cache_seconds=10)
        call(token=viewer, action="users", expected=403)
        call(token=first, action="manage", password=password, username="reader", remove=False, role="editor")
        call("/admin/posts", viewer, 401)
        editor = call(action="login", identity="reader", password=password)["token"]
        call("/admin/posts/hello", editor, 200, "PUT", title="Draft", body="Text")
        call("/admin/theme", editor, 403, "PUT", name="react", ssr=True, cache_seconds=10)
        call(token=first, action="manage", password=password, username="reader", remove=False, role="seo_manager")
        call("/admin/posts", editor, 401)
        seo = call(action="login", identity="reader", password=password)["token"]
        call("/admin/posts", seo)
        call("/admin/posts/hello", seo, 403, "PUT", title="Changed", body="Text")
        call("/admin/posts/hello", seo, 403, "DELETE")
        call("/admin/plugins", seo, 403)
        call("/admin/seo", seo, 200, "PUT", siteName="A journal")
        updated = call("/admin/seo/posts/hello", seo, 200, "PUT", title="New meta title")
        assert updated["title"]=="Draft" and not updated["published"]
        assert updated["fields"]["seo"]["title"]=="New meta title"
        call(token=first, action="manage", password=password, username="reader", remove=True)
        call("/admin/posts", seo, 401)
        call("/admin/posts", editor, 401)
        if "proxy" in call()["providers"]:
            headers = {"X-Rustle-User":"sue@EXAMPLE.TEST","X-Rustle-Groups":"reviewers"}
            call("/sso/proxy", expected=401, method="POST", extra=headers)
            headers["X-Rustle-Key"] = env["RUSTLE_PROXY_SECRET"]
            external = call("/sso/proxy", method="POST", extra=headers)
            assert external["role"] == "viewer"
            call("/admin/posts",external["token"])
            call("/admin/posts/hello", external["token"], 403, "DELETE")
            call(token=external["token"], action="users", expected=403)
            headers["X-Rustle-Groups"] = "noaccess"
            call("/sso/proxy", expected=403, method="POST", extra=headers)
            headers["X-Rustle-Groups"] = "reviewers;writers"
            assert call("/sso/proxy", method="POST", extra=headers)["role"] == "editor"
            call("/sso/oidc", expected=503, code="invalid", state="invalid")
            call("/sso/ad", expected=503, identity="nobody", password="")
        enrollment = call(token=first, action="enroll")
        assert base64.b64decode(enrollment["qr"]).startswith(b"\x89PNG")
        secret = enrollment["secret"]
        call(token=first, action="enable", password=password, code="invalid", expected=401)
        step = int(time.time()) // 30
        first_code = otp(secret, step)
        enabled = call(token=first, action="enable", password=password, code=first_code)
        assert enabled["two_factor"] and enabled["recovery"]
        call("/admin/posts", other, 401)
        call(code=first_code, expected=401, **login)
        call(expected=401, **login)
        login["identity"] = profile["email"]
        fresh = otp(secret, step + 1)
        session = call(code=fresh, **login)["token"]
        call(token=session, action="logout")
        call("/admin/posts", session, 401)
        server.terminate()
        server.wait()
        with open(database, "rb") as file:
            contents = file.read()
        for value in (password, secret, enabled["recovery"], first):
            assert value.encode() not in contents
        server, url = start()
        call(code=fresh, expected=401, **login)
        session = call(code=enabled["recovery"], **login)
        assert not session["two_factor"]
        changed = secrets.token_urlsafe(24)
        call(token=session["token"], action="update", profile=profile,
             password=password, new_password=changed)
        call(expected=401, **login)
        call(**dict(login, password=changed))
        print("Account and TOTP passed")
    finally:
        server.terminate()
        server.wait()
