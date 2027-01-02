//! 資格情報を名前に直す関数 (`CredMarshalCredentialA/W`・`CredUnmarshalCredentialA/W`・`CredIsMarshaledCredentialA/W`) と、
//! `CredGetSessionTypes`・`CredFree`。
//!
//! 構造体の中の利用者の名前は、A 版でも UTF-16 (guest/credmarshal.golden の user.test1 と u.packed.ansi)。A と W の違いは
//! 直した名前の文字の幅だけ。

use sake_winapi::encoding::Encoding;
use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{DONE, Vault, block, failed, guest, pointer, refused, text, touched};
use crate::cases::Advapi32Case;
use crate::marshal::{Array, CERT_SIZE, Credential, Kind, session_types, unmarshal};

/// 読むバイトの並びの大きさの上限。
const LARGEST: u32 = 16 << 20;

/// 番地 `at` の、構造体の中の番地。
fn inside(vault: &mut dyn Vault, at: Va) -> Result<Va, Halt> {
    pointer(vault, at)?.ok_or(Halt::Broken(Broken::State("4 GB 以上の番地の資格情報")))
}

/// 番地 `at` の、構造体の中の利用者の名前。NULL と空の名前は `None`。
fn user(vault: &mut dyn Vault, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    let name = inside(vault, at)?;
    Ok(text(vault, Encoding::Wide, name)?.filter(|name| !name.is_empty()))
}

/// 番地 `at` の、大きさと番地の組が指すバイトの並び。
fn blob(vault: &mut dyn Vault, at: Va) -> Result<Vec<u8>, Halt> {
    let [size] = guest(vault).words(at)?;
    let offset = if vault.word().is_wide() { 8 } else { 4 };
    let data = inside(vault, at.wrapping_add(offset))?;
    if size > LARGEST {
        return Err(refused(Advapi32Case::CredentialBlobOver16m));
    }
    guest(vault).read_vec(data, host_len(size))
}

/// 番地 `at` の種類 `kind` の構造体の資格情報。大きさの足りない証明書と、NULL と空の利用者の名前は `None`。
fn credential_at(vault: &mut dyn Vault, kind: Kind, at: Va) -> Result<Option<Credential>, Halt> {
    Ok(match kind {
        Kind::Cert => {
            let [size] = guest(vault).words(at)?;
            if size < CERT_SIZE {
                return Ok(None);
            }
            Some(Credential::Cert(guest(vault).read(at.wrapping_add(4))?))
        }
        Kind::UsernameTarget => user(vault, at)?.map(Credential::UsernameTarget),
        Kind::PackedUsername => user(vault, at)?.map(Credential::PackedUsername),
        Kind::BinaryBlob => Some(Credential::BinaryBlob(blob(vault, at)?)),
        Kind::SystemBlob => Some(Credential::SystemBlob(blob(vault, at)?)),
    })
}

/// A 版か W 版の `CredMarshalCredential`。
fn marshal(vault: &mut dyn Vault, chars: Encoding, (kind, credential, out): (Number, Va, WordOut)) -> Result<Answer, Halt> {
    let Some(kind) = Kind::from_number(kind.0).filter(|_| credential.get() != 0) else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let Some(credential) = credential_at(vault, kind, credential)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let name = [credential.marshal(), vec![0]].concat();
    let bytes = match chars {
        Encoding::Ansi => name,
        Encoding::Wide => name.into_iter().flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
    };
    let at = block(vault, bytes.len())?;
    guest(vault).write(Va::new(at), &bytes)?;
    guest(vault).write(out.at(), &out.encoded(at))?;
    Ok(Answer::new(1))
}

/// `CredMarshalCredentialA(種類, 構造体, 名前の受け取り先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、長すぎる名前とバイトの並びは `Refused`
/// - 後: 名前を新しいブロックに置いて番地を書いて TRUE (最後のエラーは変えない)。種類が 1 から 5 の他と、NULL の構造体と、名前に直せない
///   中身は、受け取り先に触れずに ERROR_INVALID_PARAMETER の FALSE @test(a_credential_goes_through_its_name)
///   @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_marshal_credential_a<V: Vault>(mut vault: V, args: (Number, Va, WordOut)) -> Result<Answer, Halt> {
    marshal(&mut vault, Encoding::Ansi, args)
}

/// `CredMarshalCredentialW`。
///
/// # 契約
/// - 後: 直した名前が UTF-16 の [`cred_marshal_credential_a`] @test(a_credential_goes_through_its_name) @test(sake::guests credmarshal::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_marshal_credential_a`] と同じ。
pub fn cred_marshal_credential_w<V: Vault>(mut vault: V, args: (Number, Va, WordOut)) -> Result<Answer, Halt> {
    marshal(&mut vault, Encoding::Wide, args)
}

/// 直した名前の引数。A 版は変換で例外を自分で受けるので、触れない番地は名前が無いのと同じ (guest/rawptr.golden の
/// CredUnmarshalCredentialA.text)。
fn name(vault: &mut dyn Vault, chars: Encoding, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    let read = text(vault, chars, at);
    match chars {
        Encoding::Wide => read,
        Encoding::Ansi => Ok(touched(read)?.flatten()),
    }
}

/// 資格情報の構造体を新しいブロックに作る。
fn structure(vault: &mut dyn Vault, credential: &Credential) -> Result<u32, Halt> {
    let word = vault.word();
    let at = block(vault, credential.stored_length(word))?;
    let bytes = credential.stored(at, word).ok_or_else(|| refused(Advapi32Case::HeapExhausted))?;
    guest(vault).write(Va::new(at), &bytes)?;
    Ok(at)
}

/// A 版か W 版の `CredUnmarshalCredential`。
fn unmarshal_to(vault: &mut dyn Vault, chars: Encoding, (at, kind, out): (Va, Va, WordOut)) -> Result<Answer, Halt> {
    let mut found = None;
    if let Some(name) = name(vault, chars, at)? {
        let read = unmarshal(&name);
        if let Some(value) = read.kind {
            guest(vault).write_words(kind, &[value])?;
        }
        found = read.credential;
    }
    let Some(credential) = found else {
        guest(vault).write(out.at(), &out.encoded(0))?;
        return Ok(failed(WinError::INVALID_PARAMETER));
    };
    let at = structure(vault, &credential)?;
    guest(vault).write(out.at(), &out.encoded(at))?;
    Ok(Answer::new(1))
}

/// `CredUnmarshalCredentialA(名前, 種類の受け取り先, 構造体の受け取り先)`。
///
/// # 契約
/// - 拒む: 触れない受け取り先は `Fault`、長すぎるか変換できない名前とヒープが尽きたものは `Refused`
/// - 後: 読めた名前は種類と新しいブロックの構造体を書いて TRUE (最後のエラーは変えない)。他は、種類の文字があれば種類を書き、構造体の
///   受け取り先に NULL を書いて ERROR_INVALID_PARAMETER の FALSE @test(a_credential_goes_through_its_name) @test(a_broken_name_has_no_credential)
///   @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_unmarshal_credential_a<V: Vault>(mut vault: V, args: (Va, Va, WordOut)) -> Result<Answer, Halt> {
    unmarshal_to(&mut vault, Encoding::Ansi, args)
}

/// `CredUnmarshalCredentialW`。
///
/// # 契約
/// - 拒む: 触れない名前も `Fault`。他は [`cred_unmarshal_credential_a`] と同じ
/// - 後: 名前が UTF-16 の [`cred_unmarshal_credential_a`] @test(a_credential_goes_through_its_name) @test(sake::guests credmarshal::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_unmarshal_credential_w<V: Vault>(mut vault: V, args: (Va, Va, WordOut)) -> Result<Answer, Halt> {
    unmarshal_to(&mut vault, Encoding::Wide, args)
}

/// A 版か W 版の `CredIsMarshaledCredential`。
fn is_marshaled(vault: &mut dyn Vault, chars: Encoding, at: Va) -> Result<Answer, Halt> {
    let read = name(vault, chars, at)?.is_some_and(|name| unmarshal(&name).credential.is_some());
    Ok(if read { Answer::new(1) } else { failed(WinError::INVALID_PARAMETER) })
}

/// `CredIsMarshaledCredentialA(名前)`。
///
/// # 契約
/// - 拒む: 長すぎるか変換できない名前は `Refused`
/// - 後: 読める名前なら TRUE (最後のエラーは変えない)、他は ERROR_INVALID_PARAMETER の FALSE @test(a_broken_name_has_no_credential)
///   @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_is_marshaled_credential_a<V: Vault>(mut vault: V, (name,): (Va,)) -> Result<Answer, Halt> {
    is_marshaled(&mut vault, Encoding::Ansi, name)
}

/// `CredIsMarshaledCredentialW(名前)`。
///
/// # 契約
/// - 拒む: 触れない名前は `Fault`、長すぎる名前は `Refused`
/// - 後: 名前が UTF-16 の [`cred_is_marshaled_credential_a`] @test(a_broken_name_has_no_credential) @test(sake::guests credmarshal::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_is_marshaled_credential_w<V: Vault>(mut vault: V, (name,): (Va,)) -> Result<Answer, Halt> {
    is_marshaled(&mut vault, Encoding::Wide, name)
}

/// `CredGetSessionTypes(数, 配列)`。
///
/// # 契約
/// - 拒む: 触れない配列は `Fault`
/// - 後: NULL の配列は数によらず RPC_X_NULL_REF_POINTER の FALSE。他は [`session_types`] を書いて最後のエラーを 0 にして TRUE
///   @test(session_types_fill_the_array) @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_get_session_types(mut guest: Guest<'_>, (count, out): (Number, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(failed(WinError::code::<1780>()));
    }
    for chunk in session_types(count.0, Array(out.get())) {
        guest.write(Va::new(chunk.at), &chunk.bytes)?;
    }
    Ok(DONE)
}

/// `CredFree(番地)`。LocalFree と同じに、返せない番地はそのまま返す。
///
/// # 契約
/// - 拒む: 読めるがブロックの先頭でない番地は `Refused`
/// - 後: NULL は何もしない。ブロックは返す。読めない番地は ERROR_NOACCESS で番地を返す @test(a_credential_goes_through_its_name)
///   @test(sake::guests credmarshal::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_free(blocks: &mut dyn Blocks, (buffer,): (Va,)) -> Result<Answer, Halt> {
    if buffer.get() == 0 || blocks.give(buffer.get())? {
        return Ok(Answer::new(0));
    }
    let process = blocks.process();
    match Guest::new(blocks, process).read::<1>(buffer).or_fault()? {
        Ok(_) => Err(refused(Advapi32Case::FreedNotBlock)),
        Err(_) => Ok(Answer::fail(WinError::FREED_UNREADABLE, buffer.get())),
    }
}
