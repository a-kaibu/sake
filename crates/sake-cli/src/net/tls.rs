//! ゲストが TLS で求めた接続を、握手をしてから渡す。証明書はこのプロセスの OS の信頼する根で確かめる。

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{CertificateError, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use sake_files::Stalled;
use sake_net_core::inet::outbound::{Distrust, SecureOutbound};

use super::link::{Link, Secured};
use super::peer::Peer;
use super::{CONNECTING, Calling, Network, arrived, settled, unreached};

/// TLS の接続ができなかったわけ。
#[derive(Debug)]
pub(super) enum Failed {
    /// TCP がつながらない。
    Unreached(io::Error),
    /// 相手を信じられない。
    Distrusted(Distrust),
}

/// `roots` を信じる設定。
///
/// # Errors
///
/// TLS の版を選べなければ rustls の失敗。
pub(crate) fn trusting(roots: RootCertStore) -> Result<Arc<ClientConfig>, rustls::Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions()?.with_root_certificates(roots).with_no_client_auth();
    Ok(Arc::new(config))
}

/// このプロセスの OS の信頼する根。読めない証明書は信じる根に入らない。
pub(crate) fn operating_system_roots() -> RootCertStore {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    roots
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
    pub(super) fn secure<O: SecureOutbound<Dialer = D, Socket = K, Sender = S>>(&mut self, wire: &mut O, config: &Arc<ClientConfig>) -> Result<bool, Stalled>
    where
        D: 'static,
    {
        for (dialer, endpoint, server) in wire.secure_dials() {
            let connect = self.connect.clone();
            let config = Arc::clone(config);
            let to = self.alias.outward(endpoint);
            self.securing.push(Calling::start(dialer, move || handshake(connect(to).map_err(Failed::Unreached)?, server, config)));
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
