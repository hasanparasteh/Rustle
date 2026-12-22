"""Exercise an isolated RustFS bucket configured via RUSTLE_S3_*."""
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import quote
from urllib.request import Request, urlopen
from urllib.error import HTTPError

token = secrets.token_hex()
root = TemporaryDirectory()
env = dict(os.environ, RUSTLE_HOME=root.name,RUSTLE_ROOT=root.name,RUSTLE_SITE_BIND="off",RUSTLE_BIND="127.0.0.1:0", RUSTLE_TOKEN=token,
           DATABASE_URL="sqlite::memory:")
server = subprocess.Popen([os.getenv("RUSTLE_BIN", "target/debug/rustle")],
                          env=env, stderr=subprocess.PIPE, text=True)


def call(path, status=200, data=None, headers=None):
    req = Request(url + path, data=data, headers=headers or {})
    try:
        response = urlopen(req, timeout=30)
    except HTTPError as e:
        response = e
    with response:
        body = response.read()
        assert response.status == status, (path, response.status, body[:100])
        return body, response.headers


try:
    line = server.stderr.readline()
    assert line.startswith("Rustle listening"), line
    url = line.split()[-1]
    auth = {"Authorization": "Bearer " + token}
    upload = dict(auth, **{"Content-Type": "multipart/form-data; boundary=rustle"})
    call("/media/00000000000000000000000000000000/missing.png", 404)
    files = {"پیوست.pdf": b"test document",
             "track.ogg": b"OggS",
             "image.png": Path("site/preview.png").read_bytes(),
             "story.html": b"<script>bad()</script>",
             "film.mp4": Path(os.environ["TEST_VIDEO"]).read_bytes() if os.getenv("TEST_VIDEO") else bytes(range(255))}
    for name, content in files.items():
        data = (f'--rustle\r\nContent-Disposition: form-data; name="file"; filename="{name}"\r\n'
                'Content-Type: application/octet-stream\r\n\r\n').encode() + content + b'\r\n--rustle--\r\n'
        call("/admin/media", 401, data)
        item = json.loads(call("/admin/media", data=data, headers=upload)[0])
        body, headers = call(quote(item["url"]))
        assert body == content
        if name.endswith((".html", ".pdf")):
            assert headers["Content-Disposition"].startswith("attachment")
        if name.endswith(".mp4"):
            assert headers["Content-Type"] == "video/mp4"
            assert call(quote(item["url"]), 206, headers={"Range":"bytes=2-10"})[0] == content[2:11]
            call(quote(item["url"]), 416, headers={"Range":"bytes=999999999-"})
        listed = json.loads(call("/admin/media", headers=auth)[0])
        assert item in listed
    print("RustFS upload, list, range, download and access control passed")
finally:
    server.terminate()
    server.wait()
    root.cleanup()
