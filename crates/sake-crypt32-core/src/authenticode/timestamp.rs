//! RFC 3161 の時刻の証明 (署名していない属性の timeStampToken): 署名の値にかかった時刻と、その署名者の鎖。

use super::{Checked, digest, digest_info, signed_chain};
use crate::cert::file_time;
use crate::der::{OCTET_STRING, OID, Reader, SEQUENCE};
use crate::signed::{self, Certificate, Signer};

/// Authenticode が RFC 3161 の時刻の証明を入れる属性。
pub(super) const TOKEN: &str = "1.3.6.1.4.1.311.3.3.1";
/// id-ct-TSTInfo。
const TST_INFO: &str = "1.2.840.113549.1.9.16.1.4";

/// 確かめた時刻の証明。
#[derive(Debug)]
pub(super) struct Stamp<'a> {
    /// 証明した時刻 (FILETIME の値)。
    pub time: u64,
    /// 時刻の署名者からの鎖。
    pub chain: Vec<Certificate<'a>>,
}

/// TSTInfo の messageImprint が `signature` の要約と合うかと、genTime。
fn info(content: &[u8], signature: &[u8]) -> Option<(bool, u64)> {
    let mut fields = Reader::new(Reader::new(Reader::new(content).expect(OCTET_STRING)?.body).expect(SEQUENCE)?.body);
    fields.value()?;
    fields.expect(OID)?;
    let (hash, imprint) = digest_info(fields.expect(SEQUENCE)?.body)?;
    let matches = imprint == digest(hash, std::iter::once(signature));
    fields.value()?;
    let mut time = fields.value()?;
    // genTime は秒より下を持てる (".123Z")。FILETIME の計算には秒までを使う。
    let mut whole = time.body.get(..14)?.to_vec();
    whole.push(b'Z');
    time.body = &whole;
    Some((matches, file_time(time)?))
}

/// 署名者 `signer` の時刻の証明を確かめる。属性が無ければ `Ok(None)`、確かめられないか合わなければ `Err`。
pub(super) fn stamp<'a>(signer: &Signer<'a>) -> Result<Option<Stamp<'a>>, ()> {
    let Some(attribute) = signer.unsigned_attributes.iter().find(|a| a.oid == TOKEN) else { return Ok(None) };
    let [token] = attribute.values.as_slice() else { return Err(()) };
    let data = signed::signed_data(token).ok_or(())?;
    if data.content_type != TST_INFO {
        return Err(());
    }
    let Some((true, time)) = info(data.content, signer.signature) else { return Err(()) };
    match signed_chain(&data) {
        Checked::Chain(chain) => Ok(Some(Stamp { time, chain })),
        Checked::Unsigned | Checked::UnknownForm | Checked::Unmeasured | Checked::BadDigest | Checked::BadCertificate => Err(()),
    }
}
