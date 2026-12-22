"""Check TLS interoperability with OpenSSL 3.5 or later."""
import os
import secrets
import subprocess
import tempfile
from pathlib import Path

openssl = os.getenv("OPENSSL", "openssl")
with tempfile.TemporaryDirectory() as folder:
    key = str(Path(folder) / "key.pem")
    cert = str(Path(folder) / "cert.pem")
    subprocess.run([openssl, "req", "-x509", "-newkey", "ec",
                    "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
                    "-keyout",key, "-out",cert, "-days","1",
                    "-subj", "/CN=localhost", "-addext","subjectAltName=DNS:localhost"],
                   check=True, capture_output=True)
    env = dict(os.environ, RUSTLE_ROOT=folder,RUSTLE_HOME=folder,RUSTLE_SITE_BIND="off",
               RUSTLE_TOKEN=secrets.token_hex(), RUSTLE_BIND="127.0.0.1:0",
               DATABASE_URL="sqlite::memory:", RUSTLE_TLS_KEY=key, RUSTLE_TLS_CERT=cert)
    server = subprocess.Popen([os.getenv("RUSTLE_BIN", "target/debug/rustle")],
                              env=env, stderr=subprocess.PIPE, text=True)
    try:
        line = server.stderr.readline()
        assert "https://" in line, line
        address = line.strip().split("https://")[1]
        for group in ("X25519MLKEM768","X25519"):
            result = subprocess.run([openssl,"s_client","-connect",address,
                                     "-CAfile",cert,"-verify_hostname","localhost",
                                     "-verify_return_error","-servername","localhost",
                                     "-tls1_3","-groups",group,"-quiet"],
                                    input="GET /posts HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                                    timeout=10, text=True, capture_output=True)
            if group=="X25519MLKEM768":
                assert "HTTP/1.1 200" in result.stdout, result.stderr
            else:
                assert result.returncode and "HTTP/" not in result.stdout
        print("TLS 1.3 hybrid negotiation passed. Classical-only client refused.")
    finally:
        server.terminate()
        server.wait()
