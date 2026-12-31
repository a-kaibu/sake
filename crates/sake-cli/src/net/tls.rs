//! ゲストが TLS で求めた接続を、握手をしてから渡す。証明書はこのプロセスの OS の信頼する根で確かめる。

mod verify;

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::crypto::CryptoProvider;
use rustls::{CertificateError, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use sake_files::Stalled;
use sake_net_core::inet::outbound::{Checks, Distrust, SecureOutbound};

use super::link::{Link, Secured};
use super::peer::Peer;
use verify::{Roots, Verifier};
use super::{CONNECTING, Calling, Network, arrived, settled, unreached};

/// TLS の接続ができなかったわけ。
#[derive(Debug)]
pub(super) enum Failed {
    /// TCP がつながらない。
    Unreached(io::Error),
    /// 相手を信じられない。
    Distrusted(Distrust),
}

/// 信じる根と、検査の指定ごとの接続の設定。指定ごとに分けるのは、検査を緩めた接続の再開を厳しい接続が使わないため。
pub(crate) struct Trust {
    roots: Arc<Roots>,
    provider: Arc<CryptoProvider>,
    configs: Vec<(Checks, Arc<ClientConfig>)>,
}

impl Trust {
    /// `encoded` を根として信じる。読めない証明書は信じる根に入らない。
    pub(crate) fn new(encoded: Vec<CertificateDer<'static>>) -> Self {
        let mut anchors = RootCertStore::empty();
        anchors.add_parsable_certificates(encoded.iter().cloned());
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        Self { roots: Arc::new(Roots { encoded, anchors }), provider, configs: Vec::new() }
    }

    /// このプロセスの OS の信頼する根を信じる。
    pub(crate) fn of_operating_system() -> Self {
        Self::new(rustls_native_certs::load_native_certs().certs)
    }

    /// 指定 `ignored` の接続の設定。
    ///
    /// # Errors
    ///
    /// TLS の版を選べなければ rustls の失敗。
    fn config(&mut self, ignored: Checks) -> Result<Arc<ClientConfig>, rustls::Error> {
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

/// rustls の失敗を、信じられない訳にする。
fn distrust(error: &io::Error) -> Distrust {
    let certificate = match error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(certificate)) => certificate,
        Some(rustls::Error::InvalidMessage(_)) => return Distrust::Garbled,
        _ => return Distrust::Handshake,
    };
    if matches!(certificate, CertificateError::UnknownIssuer) {
        Distrust::Issuer
    } else if matches!(certificate, CertificateError::InvalidPurpose | CertificateError::InvalidPurposeContext { .. }) {
        Distrust::Usage
    } else if matches!(certificate, CertificateError::Expired | CertificateError::ExpiredContext { .. } | CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. }) {
        Distrust::Date
    } else if matches!(certificate, CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }) {
        Distrust::Name
    } else {
        Distrust::Handshake
    }
}

/// つながった `stream` で、相手の名前を `server` として握手を終える。
fn handshake(mut stream: TcpStream, server: String, config: Arc<ClientConfig>) -> Result<Link, Failed> {
    let name = ServerName::try_from(server).map_err(|_| Failed::Distrusted(Distrust::Name))?;
    let mut connection = ClientConnection::new(config, name).map_err(|_| Failed::Distrusted(Distrust::Handshake))?;
    stream.set_read_timeout(Some(CONNECTING)).map_err(Failed::Unreached)?;
    stream.set_write_timeout(Some(CONNECTING)).map_err(Failed::Unreached)?;
    while connection.is_handshaking() {
        connection.complete_io(&mut stream).map_err(|error| {
            if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) { Failed::Unreached(error) } else { Failed::Distrusted(distrust(&error)) }
        })?;
    }
    Ok(Link::Secure(Secured::new(StreamOwned::new(connection, stream))))
}

impl<C: Fn(SocketAddr) -> io::Result<TcpStream> + Clone + Send + 'static, D, K, S: Copy + Ord> Network<C, D, K, S> {
    /// 頼まれた TLS の接続を始め、握手の終わったものをゲストに知らせる。何か知らせれば真。
    ///
    /// # Errors
    ///
    /// 内部の表の食い違いは [`Stalled::Broken`]。
    pub(super) fn secure<O: SecureOutbound<Dialer = D, Socket = K, Sender = S>>(&mut self, wire: &mut O, trust: &mut Trust) -> Result<bool, Stalled>
    where
        D: 'static,
    {
        for (dialer, endpoint, server) in wire.secure_dials() {
            let connect = self.connect.clone();
            let Ok(config) = trust.config(server.ignored) else {
                wire.distrusted(dialer, Distrust::Handshake);
                continue;
            };
            let to = self.alias.outward(endpoint);
            self.securing.push(Calling::start(dialer, move || handshake(connect(to).map_err(Failed::Unreached)?, server.name, config)));
        }
        let mut moved = false;
        for (dialer, answered) in arrived(&mut self.securing, || Err(Failed::Unreached(io::ErrorKind::Other.into()))) {
            moved = true;
            let ready = answered.and_then(|link| settled(link).map_err(Failed::Unreached));
            match ready {
                Ok((link, local)) => {
                    if let Some(socket) = wire.dialled(dialer, local)? {
                        self.peers.push(Peer::new(socket, link));
                    }
                }
                Err(Failed::Unreached(error)) => wire.unreached(dialer, unreached(&error)),
                Err(Failed::Distrusted(why)) => wire.distrusted(dialer, why),
            }
        }
        Ok(moved)
    }
}

#[cfg(test)]
mod tests;
