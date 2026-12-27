//! 資格情報を名前に直す関数 (`CredMarshalCredentialA/W`・`CredUnmarshalCredentialA/W`・`CredIsMarshaledCredentialA/W`) と、
//! `CredGetSessionTypes`・`CredFree`。
//!
//! 構造体の中の利用者の名前は、A 版でも UTF-16 (guest/credmarshal.golden の user.test1 と u.packed.ansi)。A と W の違いは
//! 直した名前の文字の幅だけ。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::marshal::{Credential, Kind, session_types, unmarshal};

use crate::cases::Advapi32Case;
use crate::{Advapi32, needs};

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Advapi32, "CredFree", portable cred_free),
    api!(Advapi32, "CredGetSessionTypes", portable cred_get_session_types),
    api!(Advapi32, "CredIsMarshaledCredentialA", portable cred_is_marshaled_credential_a),
    api!(Advapi32, "CredIsMarshaledCredentialW", portable cred_is_marshaled_credential_w),
    api!(Advapi32, "CredMarshalCredentialA", cred_marshal_credential_a),
    api!(Advapi32, "CredMarshalCredentialW", cred_marshal_credential_w),
    api!(Advapi32, "CredUnmarshalCredentialA", cred_unmarshal_credential_a),
    api!(Advapi32, "CredUnmarshalCredentialW", cred_unmarshal_credential_w),
];

/// 読む名前の長さの上限。
const LONGEST: usize = 32_767;
/// 読むバイトの並びの大きさの上限。
const LARGEST: u32 = 16 << 20;
/// CERT_CREDENTIAL_INFO の大きさ (cbSize と SHA-1 の値)。
const CERT_SIZE: u32 = 24;

/// 名前の文字の幅。
#[derive(Clone, Copy)]
enum Chars {
    Ansi,
    Wide,
}

/// 番地 `at` の、0 で終わる名前。読めなければ例外の返事、A 版は断る返事 `Err(None)`。
///
/// # 契約
/// - 拒む: [`LONGEST`] を超える名前と、変換できない A 版の名前は `Unsupported`
/// - 後: UTF-16 の単位。W 版の読めない番地は例外、A 版は `None` @test(sake::guests rawptr::the_default_host_matches_windows) @test(sake::guests credmarshal::the_default_host_matches_windows)
fn text(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok(None));
    }
    let long = || unsupported(api, Advapi32Case::CredentialTextOver32k);
    match chars {
        Chars::Wide => {
            let raised = ctx.at();
            match abi::read_wide(ctx.process(), ctx.env(), at, LONGEST).or_raise(raised)? {
                Ok(units) => Ok(Ok(Some(units.ok_or_else(long)?.units().to_vec()))),
                Err(reply) => Ok(Err(reply)),
            }
        }
        // A 版は変換で例外を自分で受けて、引数の誤りにする (guest/rawptr.golden の CredUnmarshalCredentialA.text)。
        Chars::Ansi => match abi::read_name(ctx.process(), ctx.env(), at, LONGEST, long()).or_fault()? {
            Ok(bytes) => Ok(Ok(Some(needs::wide(ctx, &bytes).ok_or(unsupported(api, Advapi32Case::UnreadableName))?))),
            Err(_fault @ sake_cpu::exec::MemFault { .. }) => Ok(Ok(None)),
        },
    }
}

/// `bytes` をプロセスのヒープの新しいブロックに置く。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `Unsupported`
/// - 後: ブロックの番地 @test(sake::guests credmarshal::the_default_host_matches_windows)
fn block(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, len: usize) -> Result<u32, End> {
    let size = sake_num::len32(len).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    ctx.heap_alloc(size)?.ok_or(unsupported(api, Advapi32Case::HeapExhausted))
}

/// 番地 `at` の種類 `kind` の構造体の資格情報。
///
/// # 契約
/// - 拒む: [`text`] と同じと、[`LARGEST`] を超えるバイトの並び
/// - 後: 資格情報。大きさの足りない証明書と、NULL と空の利用者の名前は `None`。読めなければ例外の返事 @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn credential_at(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, kind: Kind, at: Va) -> Result<Result<Option<Credential>, Reply>, End> {
    macro_rules! read {
        ($at:expr, $type:ty) => {
            match ctx.read_or_raise::<$type>($at)? {
                Ok(value) => value,
                Err(reply) => return Ok(Err(reply)),
            }
        };
    }
    Ok(Ok(match kind {
        Kind::Cert => {
            if read!(at, u32) < CERT_SIZE {
                None
            } else {
                Some(Credential::Cert(read!(at.wrapping_add(4), [u8; 20])))
            }
        }
        Kind::UsernameTarget | Kind::PackedUsername => {
            let name = Va::new(read!(at, u32));
            match text(ctx, api, Chars::Wide, name)? {
                Ok(Some(user)) if !user.is_empty() => Some(match kind {
                    Kind::PackedUsername => Credential::PackedUsername(user),
                    Kind::Cert | Kind::UsernameTarget | Kind::BinaryBlob | Kind::SystemBlob => Credential::UsernameTarget(user),
                }),
                Ok(_) => None,
                Err(reply) => return Ok(Err(reply)),
            }
        }
        Kind::BinaryBlob | Kind::SystemBlob => {
            let [size, data] = read!(at, [u32; 2]);
            if size > LARGEST {
                return Err(unsupported(api, Advapi32Case::CredentialBlobOver16m));
            }
            let bytes = match ctx.read_vec_or_raise(Va::new(data), sake::guest::host_len(size))? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(Err(reply)),
            };
            Some(match kind {
                Kind::SystemBlob => Credential::SystemBlob(bytes),
                Kind::Cert | Kind::UsernameTarget | Kind::BinaryBlob | Kind::PackedUsername => Credential::BinaryBlob(bytes),
            })
        }
    }))
}

/// `CredMarshalCredential(種類, 構造体, 名前の受け取り先)`。
///
/// # 契約
/// - 拒む: [`credential_at`] と同じ
/// - 後: 名前を新しいブロックに置いて番地を書いて TRUE (最後のエラーは変えない)。種類が 1 から 5 の他と、NULL の構造体と、名前に直せない中身は、受け取り先に触れずに ERROR_INVALID_PARAMETER の FALSE @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn marshal(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (kind, credential, out): (Number, Va, Va)) -> Result<Reply, End> {
    let Some(kind) = Kind::from_number(kind.0).filter(|_| credential.get() != 0) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let credential = match credential_at(ctx, api, kind, credential)? {
        Ok(Some(credential)) => credential,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Err(reply) => return Ok(reply),
    };
    let name = credential.marshal();
    let bytes = match chars {
        Chars::Ansi => [name, vec![0]].concat(),
        Chars::Wide => le_bytes(&name.into_iter().chain([0]).map(u16::from).collect::<Vec<u16>>()),
    };
    let at = block(ctx, api, bytes.len())?;
    if let Err(reply) = ctx.write_or_raise(Va::new(at), &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(out, &at.to_le_bytes())?, Reply::Return(TRUE)))
}

/// 資格情報の構造体を新しいブロックに作る。
///
/// # 契約
/// - 拒む: [`block`] と同じ
/// - 後: 証明書は大きさと値、利用者の名前は名前の番地と名前、バイトの並びは大きさと番地と中身 @test(sake::guests credmarshal::the_default_host_matches_windows)
fn structure(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, credential: &Credential) -> Result<Result<u32, Reply>, End> {
    let (head, body): (usize, Vec<u8>) = match credential {
        Credential::Cert(hash) => (4, hash.to_vec()),
        Credential::UsernameTarget(user) | Credential::PackedUsername(user) => (4, le_bytes(&[user.as_slice(), &[0]].concat())),
        Credential::BinaryBlob(bytes) | Credential::SystemBlob(bytes) => (8, bytes.clone()),
    };
    let at = block(ctx, api, body.len().saturating_add(head))?;
    let inner = at.wrapping_add(sake_num::len32(head).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?);
    let head = match credential {
        Credential::Cert(_) => CERT_SIZE.to_le_bytes().to_vec(),
        Credential::UsernameTarget(_) | Credential::PackedUsername(_) => inner.to_le_bytes().to_vec(),
        Credential::BinaryBlob(bytes) | Credential::SystemBlob(bytes) => {
            let size = sake_num::len32(bytes.len()).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
            [size.to_le_bytes(), inner.to_le_bytes()].concat()
        }
    };
    Ok(match ctx.write_or_raise(Va::new(at), &[head, body].concat())? {
        Ok(()) => Ok(at),
        Err(reply) => Err(reply),
    })
}

/// `CredUnmarshalCredential(名前, 種類の受け取り先, 構造体の受け取り先)`。
///
/// # 契約
/// - 拒む: [`text`] と [`structure`] の拒むもの
/// - 後: 読めた名前は種類と新しいブロックの構造体を書いて TRUE (最後のエラーは変えない)。他は、種類の文字があれば種類を書き、構造体の受け取り先に NULL を書いて ERROR_INVALID_PARAMETER の FALSE @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn unmarshal_to(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (name, kind, out): (Va, Va, Va)) -> Result<Reply, End> {
    let name = match text(ctx, api, chars, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let read = name.map(|name| unmarshal(&name));
    if let Some(value) = read.as_ref().and_then(|read| read.kind)
        && let Err(reply) = ctx.write_or_raise(kind, &value.to_le_bytes())?
    {
        return Ok(reply);
    }
    let credential = read.and_then(|read| read.credential);
    let at = match &credential {
        Some(credential) => match structure(ctx, api, credential)? {
            Ok(at) => at,
            Err(reply) => return Ok(reply),
        },
        None => 0,
    };
    if let Err(reply) = ctx.write_or_raise(out, &at.to_le_bytes())? {
        return Ok(reply);
    }
    if credential.is_some() { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_PARAMETER, FALSE) }
}

/// `CredIsMarshaledCredential(名前)`。
///
/// # 契約
/// - 拒む: [`text`] の拒むもの
/// - 後: 読める名前なら TRUE (最後のエラーは変えない)、他は ERROR_INVALID_PARAMETER の FALSE @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn is_marshaled(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, name: Va) -> Result<Reply, End> {
    let name = match text(ctx, api, chars, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if name.is_some_and(|name| unmarshal(&name).credential.is_some()) {
        Ok(Reply::Return(TRUE))
    } else {
        ctx.fail(WinError::INVALID_PARAMETER, FALSE)
    }
}

/// [`marshal`] (A 版)。
fn cred_marshal_credential_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Number, Va, Va)) -> Result<Reply, End> {
    marshal(ctx, "CredMarshalCredentialA", Chars::Ansi, args)
}

/// [`marshal`] (W 版)。
fn cred_marshal_credential_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Number, Va, Va)) -> Result<Reply, End> {
    marshal(ctx, "CredMarshalCredentialW", Chars::Wide, args)
}

/// [`unmarshal_to`] (A 版)。
fn cred_unmarshal_credential_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal_to(ctx, "CredUnmarshalCredentialA", Chars::Ansi, args)
}

/// [`unmarshal_to`] (W 版)。
fn cred_unmarshal_credential_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal_to(ctx, "CredUnmarshalCredentialW", Chars::Wide, args)
}

/// [`is_marshaled`] (A 版)。
fn cred_is_marshaled_credential_a(ctx: &mut Ctx<'_, '_, Advapi32>, (name,): (Va,)) -> Result<Reply, End> {
    is_marshaled(ctx, "CredIsMarshaledCredentialA", Chars::Ansi, name)
}

/// [`is_marshaled`] (W 版)。
fn cred_is_marshaled_credential_w(ctx: &mut Ctx<'_, '_, Advapi32>, (name,): (Va,)) -> Result<Reply, End> {
    is_marshaled(ctx, "CredIsMarshaledCredentialW", Chars::Wide, name)
}

/// `CredGetSessionTypes(数, 配列)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: NULL の配列は数によらず RPC_X_NULL_REF_POINTER の FALSE。他は [`session_types`] を書いて最後のエラーを 0 にして TRUE @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn cred_get_session_types(ctx: &mut Ctx<'_, '_, Advapi32>, (count, out): (Number, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return ctx.fail(WinError::code::<1780>(), FALSE);
    }
    for chunk in session_types(count.0) {
        if let Err(reply) = ctx.write_or_raise(out.wrapping_add(chunk.at), &chunk.bytes)? {
            return Ok(reply);
        }
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// `CredFree(番地)`。LocalFree と同じに、返せない番地はそのまま返す。
///
/// # 契約
/// - 拒む: 読めるがブロックの先頭でない番地は `Unsupported`
/// - 後: NULL は何もしない。ブロックは返す。読めない番地は ERROR_NOACCESS で番地を返す @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
fn cred_free(ctx: &mut Ctx<'_, '_, Advapi32>, (buffer,): (Va,)) -> Result<Reply, End> {
    if buffer.get() == 0 || ctx.heap_free(buffer.get()) {
        return Ok(Reply::Return(0));
    }
    match abi::probe(ctx.process(), ctx.env(), buffer, 1, sake_cpu::exec::Access::Read).or_fault()? {
        Ok(()) => Err(unsupported("CredFree", Advapi32Case::FreedNotBlock)),
        Err(_fault @ sake_cpu::exec::MemFault { .. }) => ctx.fail(WinError::FREED_UNREADABLE, buffer.get()),
    }
}
