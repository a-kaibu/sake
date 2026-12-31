//! `Authorization` の値。RFC 2617 の Digest と Basic。欄の並びは Windows 実機で測った。

use md5::Digest as _;
use sake_crypt32_core::base64::{Alphabet, written};
use sake_save::Save;

use super::Credentials;
use super::challenge::Params;

/// Digest の今の値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Digest {
    /// 問いの値。
    pub params: Params,
    /// こちらの nonce (32 桁の 16 進)。
    pub cnonce: Vec<u8>,
    /// この nonce で送った数。
    pub count: u32,
}

/// 認証を付ける要求。
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// 方法。
    pub verb: &'a [u8],
    /// 要求の行の道。
    pub uri: &'a [u8],
}

/// `parts` を `:` でつないだ MD5 の 16 進。
fn hashed(parts: &[&[u8]]) -> Vec<u8> {
    md5::Md5::digest(parts.join(&b':')).iter().flat_map(|byte| format!("{byte:02x}").into_bytes()).collect()
}

/// Basic の値。
#[must_use]
pub(super) fn basic(credentials: &Credentials) -> Vec<u8> {
    let pair = [credentials.user.as_slice(), b":", &credentials.password].concat();
    [b"Basic ".as_slice(), &written(&pair, Alphabet::Standard, b"")].concat()
}

/// `名前="値"`。
fn quoted(name: &str, value: &[u8]) -> Vec<u8> {
    [name.as_bytes(), b"=\"", value, b"\""].concat()
}

impl Digest {
    /// 通し番号 `serial` の cnonce を持つ、まだ送っていない値。
    pub(super) fn new(params: Params, serial: u64) -> Self {
        let cnonce = hashed(&[b"wininet cnonce", &serial.to_le_bytes()]);
        Self { params, cnonce, count: 0 }
    }

    /// 今の数の `Authorization` の値。
    pub(super) fn value(&self, credentials: &Credentials, realm: &[u8], request: Request<'_>) -> Vec<u8> {
        let Params { nonce, opaque, qop, algorithm } = &self.params;
        let secret = hashed(&[&credentials.user, realm, &credentials.password]);
        let secret = if self.params.session() { hashed(&[&secret, nonce, &self.cnonce]) } else { secret };
        let target = hashed(&[request.verb, request.uri]);
        let count = format!("{:08x}", self.count).into_bytes();
        let response = if *qop { hashed(&[&secret, nonce, &count, &self.cnonce, b"auth", &target]) } else { hashed(&[&secret, nonce, &target]) };
        let mut fields = vec![quoted("username", &credentials.user), quoted("realm", realm), quoted("nonce", nonce), quoted("uri", request.uri)];
        if *qop {
            fields.push(quoted("cnonce", &self.cnonce));
            fields.push([b"nc=".as_slice(), &count].concat());
        }
        if let Some(name) = algorithm {
            fields.push([b"algorithm=".as_slice(), name].concat());
        }
        fields.push(quoted("response", &response));
        if *qop {
            fields.push(quoted("qop", b"auth"));
        }
        if let Some(opaque) = opaque {
            fields.push(quoted("opaque", opaque));
        }
        [b"Digest ".as_slice(), &fields.join(&b',')].concat()
    }
}
