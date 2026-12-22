# Security and migration

## Protection boundaries

The default installer uses [X-Wing in RustCrypto HPKE](https://docs.rs/hpke/latest/hpke/kem/struct.XWing.html)
to seal the database URL, service token and a separate random data key. X-Wing
combines X25519 with ML-KEM-768. [FIPS 203](https://csrc.nist.gov/pubs/fips/203/final)
standardizes ML-KEM. The hybrid format is versioned by Rustle and depends on the
library's X-Wing implementation. Keep the matching executable and test restores
before replacing it.

- `.rustle/secrets.hpke` contains the sealed configuration. The private key defaults
  to `.rustle/identity.key`. Set `RUSTLE_KEY_FILE` before first setup to put it on a
  separate secret volume. Anyone with both files can recover the configuration.
- On Unix, new secret files are owner-only and Rustle rejects broader modes.
  Use an account-private directory and restrict Windows ACLs before first launch.
- In sealed mode, ChaCha20-Poly1305 authenticates titles, entry payloads, settings,
  revisions and RustFS file bytes. Record identifiers bind the ciphertext to the
  row or object. Slugs, kinds, timestamps, publication flags, object keys, filenames
  and sizes remain visible. Explicit environment-only installations use plaintext
  storage unless migrated.
- Passwords are hashed with Argon2id. Authenticator seeds have an additional
  password-derived encryption layer. TOTP remains compatible with Google Authenticator.
- With both PEM paths configured, native HTTPS uses TLS 1.3, the
  [rustls X25519MLKEM768 group](https://docs.rs/rustls/latest/rustls/crypto/aws_lc_rs/kx_group/static.X25519MLKEM768.html)
  and AES-256-GCM or ChaCha20-Poly1305. Clients without that group cannot connect.
  With no certificate, the default listeners use HTTP on loopback.
- Certificate signatures, external database and object-store connections, directory
  services, OIDC tokens, reverse proxies and third-party themes have their own
  cryptographic policies. Verify each deployment separately. Hybrid key exchange
  does not guarantee quantum immunity or FIPS certification.

## Seal an existing installation

Stop the old server and back up the source. Keep its existing `RUSTLE_TOKEN` in the
environment. Use a fresh home and a **different, empty** destination. The command
copies settings and entries, including drafts, and checks each decrypted result.

```sh
export RUSTLE_HOME=/srv/rustle/private
export DATABASE_URL='sqlite:///srv/rustle/legacy.db'
export RUSTLE_DESTINATION_URL='sqlite:///srv/rustle/sealed.db?mode=rwc'
# When the source uses RustFS, also set its RUSTLE_S3_* values and a fresh bucket.
export RUSTLE_DESTINATION_BUCKET=rustle-sealed
./rustle-admin --seal
```

For a RustFS migration, both buckets must be accessible with the configured
credentials. After success, set `RUSTLE_S3_BUCKET` to the destination and retain
`RUSTLE_HOME` and any key-file override. Remove the source URL and token from
the runtime environment. Start the server and verify it before retiring old copies.

If the command fails partway through, the source stays in place. Start a new attempt
with an empty destination. Back up the private key separately. Losing it prevents
recovery. There is no automatic conversion or deletion of old plaintext backups.
