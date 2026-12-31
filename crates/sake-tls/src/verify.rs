//! 相手の証明書の確かめ。検査を一つずつ調べ、ゲストが無視しないもののうち実機の順で初めのものを断る。

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::verify_server_name;
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{CertificateError, DigitallySignedStruct, RootCertStore, SignatureScheme};
use sake_crypt32_core::server::{Window, serves};
use sake_crypt32_core::signed::certificate;
use sake_net_core::inet::outbound::{Checks, Distrust};
use webpki::{EndEntityCert, ExtendedKeyUsageValidator, KeyPurposeIdIter};

/// 信じる根の証明書。
#[derive(Debug)]
pub(super) struct Roots {
    pub(super) encoded: Vec<CertificateDer<'static>>,
    pub(super) anchors: RootCertStore,
}

/// 検査の指定 `ignored` で相手を確かめる。
#[derive(Debug)]
pub(super) struct Verifier {
    pub(super) roots: Arc<Roots>,
    pub(super) provider: Arc<CryptoProvider>,
    pub(super) ignored: Checks,
}

/// 鎖をつなぐときは用途を問わない (用途は別の検査)。
struct AnyUsage;

impl ExtendedKeyUsageValidator for AnyUsage {
    fn validate(&self, _: KeyPurposeIdIter<'_, '_>) -> Result<(), webpki::Error> {
        Ok(())
    }
}

impl Verifier {
    /// 信じる根まで鎖がつながるか。自分が根の一つである証明書は信じる。
    fn chains(&self, leaf: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], at: u64) -> bool {
        if self.roots.encoded.iter().any(|root| root == leaf) {
            return true;
        }
        let at = UnixTime::since_unix_epoch(core::time::Duration::from_secs(at));
        let algorithms = self.provider.signature_verification_algorithms.all;
        EndEntityCert::try_from(leaf).is_ok_and(|parsed| parsed.verify_for_usage(algorithms, &self.roots.anchors.roots, intermediates, at, AnyUsage, None, None).is_ok())
    }

    /// 通らなかった検査。証明書が読めなければ `None`。
    fn failed(&self, leaf: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], name: &ServerName<'_>, now: u64) -> Option<Checks> {
        let held = certificate(leaf)?;
        let own = Window::of(&held)?;
        let window = intermediates.iter().try_fold(own, |window, sent| Some(window.and(Window::of(&certificate(sent)?)?)))?;
        let named = ParsedCertificate::try_from(leaf).is_ok_and(|parsed| verify_server_name(&parsed, name).is_ok());
        Some(Checks {
            issuer: !self.chains(leaf, intermediates, window.nearest(now)),
            usage: !serves(&held),
            date: !window.holds(now),
            name: !named,
        })
    }
}

/// 断る訳を rustls の失敗にする。
const fn refused(why: Distrust) -> CertificateError {
    match why {
        Distrust::Issuer => CertificateError::UnknownIssuer,
        Distrust::Usage => CertificateError::InvalidPurpose,
        Distrust::Date => CertificateError::Expired,
        Distrust::Name => CertificateError::NotValidForName,
        Distrust::Handshake | Distrust::Garbled => CertificateError::ApplicationVerificationFailure,
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(&self, leaf: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], name: &ServerName<'_>, _: &[u8], now: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let failed = self.failed(leaf, intermediates, name, now.as_secs()).ok_or(CertificateError::BadEncoding)?;
        match self.ignored.refusal(failed) {
            Some(why) => Err(refused(why).into()),
            None => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signed: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, signed: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}
