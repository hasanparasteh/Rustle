//! The bootstrap file contains the database URL, service token and a separate
//! random content key. Keep the recipient key outside the backup set.
use crate::application::StorageResult;
use hpke::{
    Deserializable, Kem, OpModeR, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256,
    kem::XWing, single_shot_open,
};
use hpke::{OpModeS, single_shot_seal};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

pub mod migrate;

const FORMAT: &[u8] = b"rustle-config-v1";
type Private = <XWing as Kem>::PrivateKey;
type Encapsulation = <XWing as Kem>::EncappedKey;

#[derive(Serialize, Deserialize)]
pub struct Secrets {
    pub database: String,
    pub token: String,
    pub data_key: [u8; 32],
}

pub struct Vault {
    config: PathBuf,
    key: PathBuf,
}

fn private_read(path: &Path) -> StorageResult<Zeroizing<Vec<u8>>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 65536 {
        return Err("invalid Rustle secret file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err("secret files must have owner-only permissions".into());
        }
    }
    Ok(Zeroizing::new(fs::read(path)?))
}

fn create_private(path: &Path, data: &[u8]) -> StorageResult<()> {
    use std::io::Write;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !dir.exists() {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

impl Vault {
    pub fn from_env() -> Self {
        let dir = env::var_os("RUSTLE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| ".rustle".into());
        let key = env::var_os("RUSTLE_KEY_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("identity.key"));
        Self {
            config: dir.join("secrets.hpke"),
            key,
        }
    }

    #[cfg(feature = "admin")]
    pub fn pending(&self) -> Self {
        Self {
            config: self.config.with_file_name("setup.hpke"),
            key: self.key.clone(),
        }
    }

    #[cfg(feature = "admin")]
    pub fn finish_setup(&self, secrets: &Secrets) -> StorageResult<()> {
        self.save(secrets)?;
        if fs::remove_file(self.pending().config).is_err() {
            eprintln!("Setup complete. Could not remove the encrypted setup.hpke file.");
        }
        Ok(())
    }

    pub fn load(&self) -> StorageResult<Option<Secrets>> {
        self.read()
    }

    pub fn read<T: serde::de::DeserializeOwned>(&self) -> StorageResult<Option<T>> {
        if !self.config.try_exists()? {
            return Ok(None);
        }
        let encrypted = private_read(&self.config)?;
        let key =
            Private::from_bytes(&private_read(&self.key)?).map_err(|_| "invalid recipient key")?;
        let data = encrypted
            .strip_prefix(FORMAT)
            .ok_or("unsupported settings file")?;
        let (header, ciphertext) = data
            .split_at_checked(Encapsulation::size())
            .ok_or("truncated settings")?;
        let encapsulation =
            Encapsulation::from_bytes(header).map_err(|_| "invalid settings header")?;
        let bytes = single_shot_open::<ChaCha20Poly1305, HkdfSha256, XWing>(
            &OpModeR::Base,
            &key,
            &encapsulation,
            FORMAT,
            ciphertext,
            FORMAT,
        )
        .map_err(|_| "could not decrypt settings")?;
        let plain = Zeroizing::new(bytes);
        Ok(Some(serde_json::from_slice(&plain)?))
    }

    pub fn save(&self, secrets: &impl Serialize) -> StorageResult<()> {
        let recipient = if self.key.try_exists()? {
            let key = Private::from_bytes(&private_read(&self.key)?)
                .map_err(|_| "invalid recipient key")?;
            XWing::sk_to_pk(&key)
        } else {
            let (key, public) = XWing::gen_keypair();
            create_private(&self.key, &key.to_bytes())?;
            public
        };
        let plain = Zeroizing::new(serde_json::to_vec(secrets)?);
        let (header, ciphertext) = single_shot_seal::<ChaCha20Poly1305, HkdfSha256, XWing>(
            &OpModeS::Base,
            &recipient,
            FORMAT,
            &plain,
            FORMAT,
        )
        .map_err(|_| "could not encrypt settings")?;
        let mut sealed = FORMAT.to_vec();
        sealed.extend_from_slice(&header.to_bytes());
        sealed.extend_from_slice(&ciphertext);
        create_private(&self.config, &sealed)
    }
}

#[test]
fn encrypted_configuration_reopens_and_rejects_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault {
        config: dir.path().join("settings"),
        key: dir.path().join("recipient"),
    };
    let secrets = Secrets {
        database: "sqlite::memory:".into(),
        token: "test-service-key".into(),
        data_key: [7; 32],
    };
    vault.save(&secrets).unwrap();
    let read = vault.load().unwrap().unwrap();
    assert_eq!(read.token, secrets.token);
    assert!(vault.save(&secrets).is_err());
    let mut bytes = fs::read(&vault.config).unwrap();
    assert!(
        !bytes
            .windows(secrets.token.len())
            .any(|s| s == secrets.token.as_bytes())
    );
    bytes.pop();
    fs::write(&vault.config, bytes).unwrap();
    assert!(vault.load().is_err());
}
