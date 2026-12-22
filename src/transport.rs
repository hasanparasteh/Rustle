use crate::application::StorageResult;
use axum::Router;
use tokio::net::TcpListener;

#[derive(Clone, Default)]
pub struct Transport {
    #[cfg(feature = "tls")]
    tls: Option<axum_server::tls_rustls::RustlsConfig>,
}

impl Transport {
    pub fn from_env() -> StorageResult<Self> {
        let cert = std::env::var_os("RUSTLE_TLS_CERT");
        let key = std::env::var_os("RUSTLE_TLS_KEY");
        #[cfg(not(feature = "tls"))]
        if cert.is_some() || key.is_some() {
            return Err("enable the tls feature".into());
        }

        #[cfg(feature = "tls")]
        {
            use rustls::{
                crypto::aws_lc_rs::{default_provider, kx_group::X25519MLKEM768},
                pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
            };
            let mut provider = default_provider();
            provider.kx_groups = vec![X25519MLKEM768];
            provider.cipher_suites.retain(|suite| {
                matches!(
                    suite.suite(),
                    rustls::CipherSuite::TLS13_AES_256_GCM_SHA384
                        | rustls::CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
                )
            });
            provider
                .clone()
                .install_default()
                .map_err(|_| "TLS provider already installed")?;
            match (cert, key) {
                (Some(cert), Some(key)) => {
                    let chain =
                        CertificateDer::pem_file_iter(cert)?.collect::<Result<Vec<_>, _>>()?;
                    let key = PrivateKeyDer::from_pem_file(key)?;
                    let mut config = rustls::ServerConfig::builder_with_provider(provider.into())
                        .with_protocol_versions(&[&rustls::version::TLS13])?
                        .with_no_client_auth()
                        .with_single_cert(chain, key)?;
                    config.alpn_protocols = vec![b"http/1.1".to_vec()];
                    let tls = axum_server::tls_rustls::RustlsConfig::from_config(config.into());
                    return Ok(Self { tls: Some(tls) });
                }
                (None, None) => {}
                _ => return Err("set both RUSTLE_TLS_CERT and RUSTLE_TLS_KEY".into()),
            }
        }
        Ok(Self::default())
    }

    pub fn scheme(&self) -> &'static str {
        #[cfg(feature = "tls")]
        if self.tls.is_some() {
            return "https";
        }
        "http"
    }

    pub async fn serve(
        self,
        listener: TcpListener,
        app: Router,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> std::io::Result<()> {
        #[cfg(feature = "tls")]
        if let Some(tls) = self.tls {
            let handle = axum_server::Handle::new();
            let server =
                axum_server::from_tcp_rustls(listener.into_std()?, tls)?.handle(handle.clone());
            tokio::spawn(async move {
                shutdown.await;
                handle.graceful_shutdown(Some(std::time::Duration::from_secs(5)));
            });
            return server.serve(app.into_make_service()).await;
        }
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await
    }
}
