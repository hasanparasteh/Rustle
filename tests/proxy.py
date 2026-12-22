"""Check both optional proxy listeners against a throwaway Rustle process."""
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
from tempfile import TemporaryDirectory
import time
from urllib.error import HTTPError, URLError
from urllib.request import urlopen, Request

nginx = os.getenv("NGINX_BIN","nginx")
openssl = os.getenv("OPENSSL","openssl")


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        return str(sock.getsockname()[1])


with TemporaryDirectory() as folder:
    root = Path(folder)
    (root/"logs").mkdir()
    secret = secrets.token_hex()
    env = dict(os.environ, RUSTLE_HOME=folder,RUSTLE_ROOT=folder,
               RUSTLE_TOKEN=secrets.token_hex(), RUSTLE_BIND="127.0.0.1:0",
               RUSTLE_SITE_BIND="127.0.0.1:0",DATABASE_URL="sqlite::memory:",
               RUSTLE_PROXY_SECRET=secret, RUSTLE_SSO_GROUPS='{"proxy:staff":"editor"}')
    server = subprocess.Popen([os.getenv("RUSTLE_BIN","target/debug/rustle")],env=env,
                              stderr=subprocess.PIPE,text=True)
    proxy = None
    try:
        api = server.stderr.readline().split()[-1].removeprefix("http://")
        site = server.stderr.readline().split()[-1].removeprefix("http://")
        config = Path("nginx.conf").read_text()
        front, back = free_port(), free_port()
        config = config.replace("127.0.0.1:3000",api).replace("127.0.0.1:4000",site)
        config = config.replace(":8080",":"+front).replace(":8081",":"+back)
        if os.getenv("CHECK_PROXY_TLS"):
            cert = root/"test.pem"
            key = root/"test.key"
            subprocess.run([openssl,"req","-x509","-newkey","ec","-pkeyopt","ec_paramgen_curve:prime256v1",
                            "-nodes","-keyout",key,"-out",cert,"-days","1","-subj","/CN=localhost"],
                           capture_output=True,check=True)
            tls_port = free_port()
            config = config.replace("# ssl_", "ssl_").replace("# listen 443 ssl;", "listen 127.0.0.1:"+tls_port+" ssl;",1)
            for name in ("api","site"):
                config = config.replace("/etc/rustle/"+name+"/fullchain.pem",str(cert))
                config = config.replace("/etc/rustle/"+name+"/key.pem",str(key))
        file = root/"test.conf"
        file.write_text(config)
        command = [nginx,"-p",folder+"/","-c",str(file)]
        subprocess.run(command+["-t"],check=True)
        proxy = subprocess.Popen(command+["-g","daemon off;"])
        host = "http://127.0.0.1:"
        for attempt in range(50):
            try:
                assert b"Latest posts" in urlopen(host+front,timeout=2).read()
                break
            except URLError:
                if attempt==49:
                    raise
                time.sleep(0.1)
        assert json.load(urlopen(host+back+"/posts",timeout=3))==[]
        forwarded = Request(host+back+"/sso/proxy",b"",headers={
            "X-Rustle-Key":secret,"X-Rustle-User":"test","X-Rustle-Groups":"staff"})
        try:
            urlopen(forwarded,timeout=5)
            raise AssertionError("Unexpected forwarded identity")
        except HTTPError as e:
            assert e.code==401
        if os.getenv("CHECK_PROXY_TLS"):
            for group in ("X25519MLKEM768","X25519"):
                result = subprocess.run([openssl,"s_client","-connect","127.0.0.1:"+tls_port,
                                         "-groups",group,"-quiet","-tls1_3","-CAfile",cert,"-verify_return_error"],
                                        input="GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                                        capture_output=True,timeout=8,text=True)
                assert ("Latest posts" in result.stdout)==(group=="X25519MLKEM768")
        print("NGINX front, API and identity header checks passed")
    finally:
        if proxy:
            proxy.terminate()
            proxy.wait(timeout=10)
        server.terminate()
        server.wait(timeout=10)
