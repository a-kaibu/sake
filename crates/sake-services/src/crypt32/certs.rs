//! 証明書の入れ物の中の証明書を探し、名前と指紋を読む関数。計算は [`sake_crypt32_core::cert`] と [`sake_crypt32_core::name`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_crypt32_core::cert::{self, Place, Property, Wanted};
use sake_crypt32_core::name::{self, Display, Written};
use sake_crypt32_core::signed;
use sake_save::Save;

use super::Crypt32;
use super::cases::Crypt32Case;
use super::query::{put, width};

/// 証明書を読む関数。
pub static APIS: [Api; 6] = [
    api!(Crypt32, "CertFindCertificateInStore", portable find_certificate),
    api!(Crypt32, "CertEnumCertificatesInStore", portable enumerate_certificates),
    api!(Crypt32, "CertFreeCertificateContext", portable free_context),
    api!(Crypt32, "CertGetNameStringW", portable name_string),
    api!(Crypt32, "CertGetCertificateContextProperty", portable context_property),
    api!(Crypt32, "CertNameToStrW", portable name_to_text),
];

/// CERT_FIND_SUBJECT_CERT。
const FIND_SUBJECT: u32 = 0x000b_0000;
/// X509_ASN_ENCODING の下位の 16 ビット。
const X509_ENCODING: u32 = 1;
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
/// 名前の長さと属性の OID の上限。
const NAME_LIMIT: usize = 0x1_0000;

/// 渡した CERT_CONTEXT。
#[derive(Debug, Clone, Save)]
pub(super) struct Handed {
    /// 証明書の入ったメッセージ。
    #[save(1)]
    message: Vec<u8>,
    /// メッセージの中の番号。
    #[save(2)]
    at: u32,
    /// 入れ物のハンドル。
    #[save(3)]
    store: u32,
}

fn bad_pointer(api: &'static str) -> End {
    unsupported(api, Crypt32Case::UnreadablePointer)
}

fn read_word(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, at: Va) -> Result<u32, End> {
    abi::read_value::<u32>(ctx.process(), ctx.env(), at).or_fault()?.map_err(|_| bad_pointer(api))
}

/// CRYPT_DATA_BLOB (`at` の大きさと番地) の指すバイト。
fn read_blob(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, at: Va) -> Result<Vec<u8>, End> {
    let size = read_word(ctx, api, at)?;
    let (pointer_at, high_at) = cert::blob_pointer(width(ctx), at.get());
    let data = read_word(ctx, api, Va::new(pointer_at))?;
    // x64 の番地の上半分が 0 でなければ 4 GiB から先で読めない。
    if let Some(high_at) = high_at
        && read_word(ctx, api, Va::new(high_at))? != 0
    {
        return Err(bad_pointer(api));
    }
    let size = usize::try_from(size).ok().filter(|&size| size <= NAME_LIMIT).ok_or(bad_pointer(api))?;
    abi::read_vec(ctx.process(), ctx.env(), Va::new(data), size).or_fault()?.map_err(|_| bad_pointer(api))
}

/// `handed` の指す証明書の、`read` が取り出すもの。
fn read_handed<T>(handed: &Handed, read: impl FnOnce(&signed::Certificate<'_>) -> T) -> Result<T, End> {
    let data = signed::signed_data(&handed.message).ok_or(state("渡した署名が読めない"))?;
    let certificate = cert::enumerated(&data, sake::guest::host_len(handed.at)).ok_or(state("無い証明書の番号"))?;
    Ok(read(certificate))
}

/// `message` の `at` 番目の証明書の CERT_CONTEXT を作って渡す。
fn hand_out(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, handed: Handed) -> Result<u32, End> {
    let unread = || unsupported(api, Crypt32Case::UnreadCertificate);
    // 大きさは置く番地によらないので、番地 0 で作って確保してから作り直す。
    let store = handed.store;
    let word = width(ctx);
    let sized = read_handed(&handed, |certificate| cert::context(certificate, Place { word, base: 0, store }))?.ok_or_else(unread)?;
    let size = u32::try_from(sized.len()).map_err(|_| unread())?;
    let base = ctx.heap_alloc(size)?.ok_or(unsupported(api, Crypt32Case::HeapExhausted))?;
    let built = read_handed(&handed, |certificate| cert::context(certificate, Place { word, base, store }))?.ok_or_else(unread)?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(base), &built).or_fault()?.map_err(|_| state("確保したばかりの場所に書けない"))?;
    ctx.dll_mut().contexts.insert(base, handed);
    Ok(base)
}

/// 渡した CERT_CONTEXT を放す。NULL は何もしない。
fn release(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, context: u32) -> Result<(), End> {
    if context == 0 {
        return Ok(());
    }
    ctx.dll_mut().contexts.remove(&context).ok_or(unsupported(api, Crypt32Case::UnknownHandle))?;
    if !ctx.heap_free(context) {
        return Err(state("CERT_CONTEXT を解放できない"));
    }
    Ok(())
}

/// `previous` の次から `pick` の選ぶ証明書を渡す。無ければ NULL と CRYPT_E_NOT_FOUND。
fn next_certificate(
    ctx: &mut Ctx<'_, '_, Crypt32>,
    api: &'static str,
    (store, previous): (u32, u32),
    pick: impl FnOnce(&signed::SignedData<'_>, usize) -> Option<usize>,
) -> Result<Reply, End> {
    let message = ctx.dll().opened.store(store).ok_or(unsupported(api, Crypt32Case::UnknownHandle))?.to_vec();
    let from = if previous == 0 {
        0
    } else {
        let handed = ctx.dll().contexts.get(&previous).ok_or(unsupported(api, Crypt32Case::UnknownHandle))?;
        sake::guest::host_len(handed.at).saturating_add(1)
    };
    release(ctx, api, previous)?;
    let data = signed::signed_data(&message).ok_or(state("渡した署名が読めない"))?;
    let Some(at) = pick(&data, from) else {
        // 番地の幅いっぱいの NULL を返す。
        ctx.set_last_error(WinError::CRYPT_NOT_FOUND)?;
        return Ok(Reply::Return64(0));
    };
    let at = u32::try_from(at).map_err(|_| state("32 ビットに収まらない証明書の番号"))?;
    let context = hand_out(ctx, api, Handed { message, at, store })?;
    Ok(Reply::Return64(u64::from(context)))
}

fn find_certificate(ctx: &mut Ctx<'_, '_, Crypt32>, (store, encoding, flags, kind, wanted, previous): (Va, Flags, Flags, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CertFindCertificateInStore";
    if kind.0 != FIND_SUBJECT || flags.0 != 0 || encoding.0 & 0xffff != X509_ENCODING {
        return Err(unsupported(API, Crypt32Case::UnreadSearch));
    }
    let [serial_at, issuer_at] = cert::serial_and_issuer(width(ctx), wanted.get());
    let serial = read_blob(ctx, API, Va::new(serial_at))?;
    let issuer = read_blob(ctx, API, Va::new(issuer_at))?;
    next_certificate(ctx, API, (store.get(), previous.get()), |data, from| cert::find(data, Wanted { issuer: &issuer, serial: &serial }, from))
}

fn enumerate_certificates(ctx: &mut Ctx<'_, '_, Crypt32>, (store, previous): (Va, Va)) -> Result<Reply, End> {
    next_certificate(ctx, "CertEnumCertificatesInStore", (store.get(), previous.get()), |data, from| (from < data.certificates.len()).then_some(from))
}

fn free_context(ctx: &mut Ctx<'_, '_, Crypt32>, (context,): (Va,)) -> Result<Reply, End> {
    release(ctx, "CertFreeCertificateContext", context.get())?;
    Ok(Reply::Return(1))
}

/// `context` の証明書の、`read` が取り出すもの。
fn of_certificate<T>(ctx: &Ctx<'_, '_, Crypt32>, api: &'static str, context: u32, read: impl FnOnce(&signed::Certificate<'_>) -> T) -> Result<T, End> {
    let handed = ctx.dll().contexts.get(&context).ok_or(unsupported(api, Crypt32Case::UnknownHandle))?;
    read_handed(handed, read)
}

/// `text` を長さ `room` の入れ物 `buffer` に書き、書いた長さ (NUL を含む) を返す。入れ物が無ければ要る長さ。
fn answer_text(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, text: &Written, (buffer, room): (u32, u32)) -> Result<Reply, End> {
    if buffer == 0 || room == 0 {
        return Ok(Reply::Return(text.needed()));
    }
    let units = text.fitted(room);
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(buffer), &bytes).or_fault()?.map_err(|_| unsupported(api, Crypt32Case::UnwritableOut))?;
    let written = u32::try_from(units.len()).map_err(|_| state("32 ビットに収まらない名前の長さ"))?;
    Ok(Reply::Return(written))
}

fn name_string(ctx: &mut Ctx<'_, '_, Crypt32>, (context, kind, flags, parameter, buffer, room): (Va, Flags, Flags, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "CertGetNameStringW";
    let unread = || unsupported(API, Crypt32Case::UnreadName);
    if flags.0 & !name::ISSUER_FLAG != 0 {
        return Err(unread());
    }
    let attribute = match kind.0 {
        ATTRIBUTE_TYPE => {
            let oid = abi::read_c_string(ctx.process(), ctx.env(), parameter, NAME_LIMIT).or_fault()?.map_err(|_| bad_pointer(API))?;
            oid.and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(unread)?
        }
        _ => String::new(),
    };
    let display = match kind.0 {
        EMAIL_TYPE => Display::Email,
        RDN_TYPE => Display::Whole(if parameter.get() == 0 { 0 } else { read_word(ctx, API, parameter)? }),
        ATTRIBUTE_TYPE => Display::Attribute(&attribute),
        SIMPLE_TYPE | FRIENDLY_TYPE => Display::Simple,
        _ => return Err(unread()),
    };
    let text = of_certificate(ctx, API, context.get(), |certificate| {
        let of_issuer = flags.0 & name::ISSUER_FLAG != 0;
        name::display(if of_issuer { certificate.issuer } else { certificate.subject }, &display)
    })?
    .ok_or_else(unread)?;
    answer_text(ctx, API, &text, (buffer.get(), room.0))
}

fn name_to_text(ctx: &mut Ctx<'_, '_, Crypt32>, (encoding, name_blob, kind, buffer, room): (Flags, Va, Flags, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "CertNameToStrW";
    if encoding.0 & 0xffff != X509_ENCODING {
        return Err(unsupported(API, Crypt32Case::UnreadName));
    }
    let encoded = read_blob(ctx, API, name_blob)?;
    let text = name::text(&encoded, kind.0).ok_or(unsupported(API, Crypt32Case::UnreadName))?;
    answer_text(ctx, API, &text, (buffer.get(), room.0))
}

fn context_property(ctx: &mut Ctx<'_, '_, Crypt32>, (context, id, data, size): (Va, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CertGetCertificateContextProperty";
    let property = of_certificate(ctx, API, context.get(), |certificate| cert::property(certificate.encoded, id.0))?;
    let value = match property {
        Property::Value(value) => value,
        Property::Missing => return ctx.fail(WinError::CRYPT_NOT_FOUND, 0),
        Property::Unread => return Err(unsupported(API, Crypt32Case::UnreadProperty)),
    };
    let needed = u32::try_from(value.len()).map_err(|_| state("32 ビットに収まらない性質"))?;
    if data.get() != 0 {
        let room = read_word(ctx, API, size)?;
        if room < needed {
            put(ctx, API, size.get(), needed)?;
            return ctx.fail(WinError::MORE_DATA, 0);
        }
        abi::write_bytes(ctx.process(), ctx.env(), data, &value).or_fault()?.map_err(|_| unsupported(API, Crypt32Case::UnwritableOut))?;
    }
    put(ctx, API, size.get(), needed)?;
    Ok(Reply::Return(1))
}
