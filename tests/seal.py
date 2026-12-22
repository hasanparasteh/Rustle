"""Check the offline migration without touching a configured installation."""
import json
import os
from pathlib import Path
import secrets
import subprocess
from tempfile import TemporaryDirectory
from urllib.request import Request, urlopen

binary = str(Path(os.getenv("RUSTLE_BIN", "target/debug/rustle")).resolve())
token = secrets.token_hex()
headers = {"Authorization":"Bearer " + token, "Content-Type":"application/json"}


def start():
    server = subprocess.Popen([binary], env=env, stderr=subprocess.PIPE, text=True)
    line = server.stderr.readline()
    assert line.startswith("Rustle listening"), line
    return server, line.split()[-1]


def api(path, data=None):
    form = json.dumps(data).encode() if data is not None else None
    method = "PUT" if data is not None else "GET"
    req = Request(url+path, form, headers, method=method)
    with urlopen(req, timeout=10) as response:
        return json.load(response)


with TemporaryDirectory() as folder:
    root = Path(folder)
    env = dict(os.environ, RUSTLE_HOME=folder,RUSTLE_ROOT=folder,RUSTLE_SITE_BIND="off",
               RUSTLE_BIND="127.0.0.1:0",RUSTLE_TOKEN=token,
               DATABASE_URL=f"sqlite://{folder}/original.db?mode=rwc",
               RUSTLE_DESTINATION_URL=f"sqlite://{folder}/encrypted.db?mode=rwc")
    server,url = start()
    try:
        for index in range(52):
            api("/admin/posts/article-" + str(index), dict(title="Original text",body="Hello",published=index%2 == 0))
        page = api("/admin/pages/start",dict(title="A page",body="Keep private"))
        settings = api("/admin/seo",{"siteName":"Installed site"})
        last = api("/admin/posts?offset=50")
        media = api("/admin/media") if "RUSTLE_S3_ENDPOINT" in env else []
        assert len(last)==2
    finally:
        server.terminate()
        server.wait()

    saved = (root/"original.db").read_bytes()
    subprocess.run([binary,"--seal"],env=env,check=True,timeout=60)
    repeat = subprocess.run([binary,"--seal"],env=env,capture_output=True,timeout=10)
    assert repeat.returncode and "RUSTLE_HOME" in repeat.stderr.decode()
    assert (root/"original.db").read_bytes()==saved
    encrypted = (root/"encrypted.db").read_bytes()
    assert all(value not in encrypted for value in (b"Installed site",b"Keep private",b"Original text"))
    for name in ["DATABASE_URL","RUSTLE_TOKEN","RUSTLE_DESTINATION_URL"]:
        env.pop(name)
    if "RUSTLE_S3_ENDPOINT" in env:
        env["RUSTLE_S3_BUCKET"]=env.pop("RUSTLE_DESTINATION_BUCKET")
    server,url = start()
    try:
        assert api("/admin/posts?offset=50")==last
        assert api("/admin/pages/start")==page
        assert api("/seo")==settings
        if media:
            assert len(api("/admin/media"))==len(media)
            with urlopen(url+media[0]["url"],timeout=10) as response:
                assert response.read()
        print("Verified sealed copy, pagination, draft, settings, restart and refusal to overwrite")
    finally:
        server.terminate()
        server.wait()
