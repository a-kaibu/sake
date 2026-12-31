//! ホストの TLS のクライアントの設定。証明書の検査を、ゲストが無視するものを除いて実機の順で調べる。
//!
//! rustls の検証器は `Arc<dyn ..>` で渡すので、Flux で確かめる crate に置けない (docs/flux.md)。検査の順と期間と用途の計算は、
//! Flux で確かめる sake-net-core と sake-crypt32-core にある。

mod verify;

use std::sync::Arc;

use rustls::crypto::CryptoProvider;
use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, RootCertStore};
use sake_net_core::inet::outbound::Checks;

use verify::{Roots, Verifier};

/// 信じる根と、検査の指定ごとの接続の設定。指定ごとに分けるのは、検査を緩めた接続の再開を厳しい接続が使わないため。
pub struct Trust {
    roots: Arc<Roots>,
    provider: Arc<CryptoProvider>,
    configs: Vec<(Checks, Arc<ClientConfig>)>,
}

impl Trust {
    /// `encoded` を根として信じる。読めない証明書は信じる根に入らない。
    #[must_use]
    pub fn new(encoded: Vec<CertificateDer<'static>>) -> Self {
        let mut anchors = RootCertStore::empty();
        anchors.add_parsable_certificates(encoded.iter().cloned());
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        Self { roots: Arc::new(Roots { encoded, anchors }), provider, configs: Vec::new() }
    }

    /// このプロセスの OS の信頼する根を信じる。
    #[must_use]
    pub fn of_operating_system() -> Self {
        Self::new(rustls_native_certs::load_native_certs().certs)
    }

    /// 指定 `ignored` の接続の設定。
    ///
    /// # Errors
    ///
    /// TLS の版を選べなければ rustls の失敗。
    pub fn config(&mut self, ignored: Checks) -> Result<Arc<ClientConfig>, rustls::Error> {
        if let Some((_, held)) = self.configs.iter().find(|(made, _)| *made == ignored) {
            return Ok(Arc::clone(held));
        }
        let verifier = Arc::new(Verifier { roots: Arc::clone(&self.roots), provider: Arc::clone(&self.provider), ignored });
        let builder = ClientConfig::builder_with_provider(Arc::clone(&self.provider)).with_safe_default_protocol_versions()?;
        let config = Arc::new(builder.dangerous().with_custom_certificate_verifier(verifier).with_no_client_auth());
        self.configs.push((ignored, Arc::clone(&config)));
        Ok(config)
    }
}
