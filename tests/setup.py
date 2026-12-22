"""Fresh install, private state, restart and fail-closed configuration."""
import json
import os
from pathlib import Path
import secrets
import sqlite3
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urlencode
from urllib.request import urlopen, Request

binary = str(Path(os.getenv("RUSTLE_BIN", "target/debug/rustle")).resolve())
password = secrets.token_urlsafe(27)


def start():
    return subprocess.Popen([binary], cwd=folder, env=env, stderr=subprocess.PIPE, text=True)


def get(path):
    with urlopen(url+path, timeout=15) as result:
        return json.load(result)


def check():
    assert get("/posts/hello-world")["title"] == "Hello World"
    assert get("/pages/hello")["title"] == "Hello writer"
    assert get("/theme")["name"] == "Rustle"
    assert len(get("/pages"))==len(get("/posts"))==1
    data = {"action":"login","identity":"writer@example.org","password":password}
    req = Request(url+"/auth", json.dumps(data).encode(), {"Content-Type":"application/json"})
    assert json.load(urlopen(req, timeout=20))["owner"]


with TemporaryDirectory() as folder:
    root = Path(folder)
    env = dict(os.environ,RUSTLE_BIND="127.0.0.1:0",RUSTLE_HOME=str(root / ".rustle"),
               RUSTLE_ROOT=folder,RUSTLE_SITE_BIND="off")
    for key in ["DATABASE_URL","RUSTLE_TOKEN","RUSTLE_TLS_KEY","RUSTLE_TLS_CERT","RUSTLE_KEY_FILE"]:
        env.pop(key,None)
    locales = root / "locales"
    locales.mkdir()
    german = {"name":"Deutsch","messages":{"Owner":"<Besitzer>"}}
    (locales / "de.json").write_text(json.dumps(german))
    server = start()
    try:
        line = server.stderr.readline()
        assert line.startswith("Rustle setup "),line
        setup = line.split()[-1]
        url = setup.removesuffix("/setup")
        code = server.stderr.readline().strip().split()[-1]
        form = urlopen(setup,timeout=10).read()
        assert b"SQLite" in form and code.encode() not in form
        request = Request(setup, headers={"Accept-Language":"de-DE,de"})
        german_form = urlopen(request, timeout=10).read()
        assert b'lang="de"' in german_form and b'&lt;Besitzer&gt;' in german_form
        assert b'<Besitzer>' not in german_form and b'Database file' in german_form
        request = Request(setup, headers={"Cookie":"rustle_lang=fa","Accept-Language":"de"})
        assert b'lang="fa" dir="rtl"' in urlopen(request, timeout=10).read()
        data = dict(code="wrong",username="writer",email="writer@example.org",
                    password=password,driver="sqlite",file="test.db")
        response = urlopen(setup,urlencode(data).encode(),timeout=20).read()
        assert b"Check the setup code" in response
        assert not (root/"test.db").exists()
        data["code"] = code
        response = urlopen(setup,urlencode(data).encode(),timeout=20).read()
        assert b"Welcome back" in response, response[:90]
        check()
    finally:
        server.terminate()
        server.wait()

    config = root/".rustle"/"secrets.hpke"
    key = root/".rustle"/"identity.key"
    for file in [config,key]:
        assert file.is_file()
        if os.name!="nt":
            assert file.stat().st_mode & 0o077 == 0
    for file in [config,root/"test.db"]:
        raw = file.read_bytes()
        for value in (password,"writer@example.org","Hello writer","Hello World","sqlite://test.db"):
            assert value.encode() not in raw
    server = start()
    try:
        line = server.stderr.readline()
        assert line.startswith("Rustle listening"),line
        url = line.split()[-1]
        check()
    finally:
        server.terminate()
        server.wait()
    key.write_bytes(secrets.token_bytes(len(key.read_bytes())))
    server = start()
    _, logs = server.communicate(timeout=10)
    assert server.returncode and "Rustle setup" not in logs and password not in logs
    print("Private setup, seed, encrypted database, reboot and wrong key checks passed")

    # Simulate the database going read-only after saving the owner and first post.
    interrupted = root / "interrupted.db"
    with sqlite3.connect(interrupted) as db:
        db.executescript("""
            CREATE TABLE rustle_entries (
                kind TEXT, slug TEXT, title TEXT, published INTEGER, updated INTEGER,
                payload TEXT, PRIMARY KEY (kind, slug)
            );
            CREATE TRIGGER stop_setup BEFORE INSERT ON rustle_entries
                WHEN NEW.kind = 'pages' BEGIN SELECT RAISE(FAIL, 'interrupted'); END;
        """)
    private = root / "recovery"
    env["RUSTLE_HOME"] = str(private)
    server = start()
    try:
        setup = server.stderr.readline().split()[-1]
        data.update(code=server.stderr.readline().split()[-1], file=interrupted.name)
        response = urlopen(setup, urlencode(data).encode(), timeout=20).read()
        assert b"Setup was interrupted" in response
        assert not (private / "secrets.hpke").exists()
        pending = private / "setup.hpke"
        assert password.encode() not in pending.read_bytes()
        assert b"writer@example.org" not in pending.read_bytes()
    finally:
        server.terminate()
        server.wait()

    with db:
        assert db.execute("SELECT COUNT(*) FROM rustle_entries").fetchone()[0] == 2
        db.execute("DROP TRIGGER stop_setup")
    db.close()
    server = start()
    try:
        line = server.stderr.readline()
        assert line.startswith("Rustle listening"), line
        url = line.split()[-1]
        check()
        assert not pending.exists() and (private / "secrets.hpke").exists()
        print("Resuming an interrupted private installation passed")
    finally:
        server.terminate()
        server.wait()
