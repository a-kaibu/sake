//! 渡した証明書の名前と性質、名前の DER を読む関数。計算は [`crate::cert`] と [`crate::name`]。

use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::certs::{NAME_LIMIT, X509_ENCODING, read_blob, read_handed};
use super::messages::answer_bytes;
use super::{Crypt32Case, View, refused, word_at, write_out};
use crate::cert::{self, Property};
use crate::name::{self, Display, Written};
use crate::signed;

#[cfg(test)]
mod tests;

/// CERT_NAME_EMAIL_TYPE。
const EMAIL_TYPE: u32 = 1;
/// CERT_NAME_RDN_TYPE。
const RDN_TYPE: u32 = 2;
/// CERT_NAME_ATTR_TYPE。
const ATTRIBUTE_TYPE: u32 = 3;
/// CERT_NAME_SIMPLE_DISPLAY_TYPE。
const SIMPLE_TYPE: u32 = 4;
/// CERT_NAME_FRIENDLY_DISPLAY_TYPE。
const FRIENDLY_TYPE: u32 = 5;

/// `context` の証明書の、`read` が取り出すもの。
fn of_certificate<T>(view: &View<'_>, context: Va, read: impl FnOnce(&signed::Certificate<'_>) -> T) -> Result<T, Halt> {
    let handed = view.state.contexts.get(&context.get()).ok_or_else(|| refused(Crypt32Case::UnknownHandle))?;
    read_handed(handed, read)
}

/// `text` を長さ `room` の入れ物 `buffer` に書き、書いた長さ (NUL を含む) を返す。入れ物が無ければ要る長さ。
fn answer_text(view: &mut View<'_>, text: &Written, (buffer, room): (Va, u32)) -> Result<Answer, Halt> {
    if buffer.get() == 0 || room == 0 {
        return Ok(Answer::new(text.needed()));
    }
    let units = text.fitted(room);
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    write_out(&mut view.guest, buffer, &bytes)?;
    let written = sake_num::len32(units.len()).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
    Ok(Answer::new(written))
}

/// `CertGetNameStringW(証明書, 種類, 旗, 引数, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: 測っていない種類か旗か名前、渡していない証明書、読めないか書けない番地は `Refused`
/// - 後: 書いた長さ (NUL を含む)、入れ物が無ければ要る長さ @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn name_string(mut view: View<'_>, (context, Flags(kind), Flags(flags), parameter, buffer, Flags(room)): (Va, Flags, Flags, Va, Va, Flags)) -> Result<Answer, Halt> {
    let unread = || refused(Crypt32Case::UnreadName);
    if flags & !name::ISSUER_FLAG != 0 {
        return Err(unread());
    }
    let attribute = match kind {
        ATTRIBUTE_TYPE => {
            let oid = refuse_fault(view.guest.c_string(parameter, NAME_LIMIT), Crypt32Case::UnreadablePointer)?;
            oid.and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(unread)?
        }
        _ => String::new(),
    };
    let display = match kind {
        EMAIL_TYPE => Display::Email,
        RDN_TYPE => Display::Whole(if parameter.get() == 0 { 0 } else { word_at(&mut view.guest, parameter)? }),
        ATTRIBUTE_TYPE => Display::Attribute(&attribute),
        SIMPLE_TYPE | FRIENDLY_TYPE => Display::Simple,
        _ => return Err(unread()),
    };
    let text = of_certificate(&view, context, |certificate| {
        let of_issuer = flags & name::ISSUER_FLAG != 0;
        name::display(if of_issuer { certificate.issuer } else { certificate.subject }, &display)
    })?
    .ok_or_else(unread)?;
    answer_text(&mut view, &text, (buffer, room))
}

/// `CertNameToStrW(符号化, 名前, 形, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: X.509 でない符号化、読めない名前か形、読めないか書けない番地は `Refused`
/// - 後: 書いた長さ (NUL を含む)、入れ物が無ければ要る長さ @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn name_to_text(mut view: View<'_>, (Flags(encoding), name_blob, Flags(kind), buffer, Flags(room)): (Flags, Va, Flags, Va, Flags)) -> Result<Answer, Halt> {
    if encoding & 0xffff != X509_ENCODING {
        return Err(refused(Crypt32Case::UnreadName));
    }
    let encoded = read_blob(&mut view.guest, view.word, name_blob)?;
    let text = name::text(&encoded, kind).ok_or_else(|| refused(Crypt32Case::UnreadName))?;
    answer_text(&mut view, &text, (buffer, room))
}

/// `CertGetCertificateContextProperty(証明書, 性質, 出力, 大きさ)`。
///
/// # 契約
/// - 拒む: 渡していない証明書、測っていない性質、読めないか書けない番地は `Refused`
/// - 後: 持たない性質は FALSE と CRYPT_E_NOT_FOUND、足りない大きさは大きさを書いて ERROR_MORE_DATA @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn context_property(mut view: View<'_>, (context, Flags(id), data, size): (Va, Flags, Va, Va)) -> Result<Answer, Halt> {
    let value = match of_certificate(&view, context, |certificate| cert::property(certificate.encoded, id))? {
        Property::Value(value) => value,
        Property::Missing => return Ok(Answer::fail(WinError::CRYPT_NOT_FOUND, 0)),
        Property::Unread => return Err(refused(Crypt32Case::UnreadProperty)),
    };
    answer_bytes(&mut view, &value, (data, size))
}
