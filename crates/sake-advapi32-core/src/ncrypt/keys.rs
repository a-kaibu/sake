//! 鍵を作り・読み込み・書き出し・署名する関数。答えは [`sake_cng_core::ncrypt`]。

use sake_cng_core::ncrypt::{Creation, Export, Flagged, Import, Opening, Signing, Verification};
use sake_cng_core::storage::{INVALID_HANDLE, SUCCESS};
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::{BufferListAt, HandleOut, PaddingAt};
use sake_winapi::step::{Answer, Halt};

use super::{NcryptCase, ObjectHandle, View, answered, give_handle, on_key_status, refused, on_named, refused_provider};
use crate::cng_guest::{room, seed};
use crate::random::Stream;

#[cfg(test)]
mod tests;

/// `NCryptCreatePersistedKey(提供者, 鍵の出力先, アルゴリズム, 鍵の名前, 旧い鍵の種類, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、[`sake_cng_core::ncrypt::NcryptKeys::create`] の拒むもの、書けない出力先は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、他は create の答えで、成功ならだけ鍵を書く。NULL のアルゴリズムは最後のエラーを 0 にする @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 鍵を置いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn create_persisted_key(
    mut view: View<'_>,
    (ObjectHandle(provider), out, algorithm, name, Flags(spec), Flags(flags)): (ObjectHandle, HandleOut, Va, Va, Flags, Flags),
) -> Result<Answer, Halt> {
    on_named(&mut view, (provider, out, name), |mut cng, state, name| {
        let algorithm = cng.name_at(algorithm)?;
        let status = match state.keys.create(Creation { algorithm: algorithm.as_deref(), name: name.as_deref(), spec, flags }).ok_or_else(|| refused(NcryptCase::UnmeasuredCreate))? {
            Ok(key) => {
                state.keys.opened_by(Opening { key, provider });
                give_handle(&mut cng.guest, out, key)?;
                SUCCESS
            }
            Err(status) => status,
        };
        Ok(on_key_status(status, algorithm.is_none()))
    })
}

/// `NCryptFinalizeKey(鍵, 旗)`。
///
/// # 契約
/// - 拒む: 作れない鍵は `Refused`
/// - 後: [`sake_cng_core::ncrypt::NcryptKeys::finalize`] の答え。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 乱数の番号を進めた後で作れずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn finalize_key(mut view: View<'_>, (ObjectHandle(handle), Flags(flags)): (ObjectHandle, Flags)) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredCreate);
    let seed = if state.keys.pending(handle) { seed(Stream::KeyStorage, &mut state.randoms) } else { [0; 32] };
    let answer = state.keys.finalize(Flagged { handle, flags }, seed).ok_or_else(|| refused(NcryptCase::UnmeasuredCreate))?;
    answered(&mut cng, answer, (Va::new(0), Va::new(0)))
}

/// `NCryptImportKey(提供者, 包む鍵, 並びの種類, 追加の引数, 鍵の出力先, 並び, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、包む鍵と追加の引数、NULL の出力先、[`sake_cng_core::ncrypt::NcryptKeys::import`] の拒むもの、書けない出力先は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、他は import の答えで、成功ならだけ鍵を書く @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 鍵を置いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn import_key(
    mut view: View<'_>,
    (ObjectHandle(provider), wrap, kind, parameters, out, input, length, Flags(flags)): (ObjectHandle, ObjectHandle, Va, BufferListAt, HandleOut, Va, Capacity, Flags),
) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnreadableName);
    let unmeasured = || refused(NcryptCase::UnmeasuredImport);
    if let Some(answer) = refused_provider(state, provider)? {
        return Ok(answer);
    }
    if wrap.0 != 0 || parameters.at().get() != 0 || out.at().get() == 0 {
        return Err(unmeasured());
    }
    let kind = cng.name_at(kind)?;
    cng.case = NcryptCase::UnmeasuredImport.into();
    let blob = if input.get() == 0 { None } else { Some(cng.bytes_at(input, length)?) };
    let imported = state.keys.import(Import { kind: kind.as_deref(), blob: blob.as_deref(), flags }).ok_or_else(unmeasured)?;
    let status = match imported.result {
        Ok(key) => {
            state.keys.opened_by(Opening { key, provider });
            give_handle(&mut view.guest, out, key)?;
            SUCCESS
        }
        Err(status) => status,
    };
    Ok(on_key_status(status, imported.cleared))
}

/// `NCryptExportKey(鍵, 包む鍵, 並びの種類, 追加の引数, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 包む鍵と追加の引数、NULL の大きさの出力先、[`sake_cng_core::ncrypt::NcryptKeys::export`] の拒むもの、書けない出力先は `Refused`
/// - 後: export の答えを書く @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn export_key(
    mut view: View<'_>,
    (ObjectHandle(handle), wrap, kind, parameters, out, length, result, Flags(flags)): (ObjectHandle, ObjectHandle, Va, BufferListAt, Va, Capacity, Va, Flags),
) -> Result<Answer, Halt> {
    let unmeasured = || refused(NcryptCase::UnmeasuredExport);
    if wrap.0 != 0 || parameters.at().get() != 0 || result.get() == 0 {
        return Err(unmeasured());
    }
    let (mut cng, state) = view.parts(NcryptCase::UnreadableName);
    let kind = cng.name_at(kind)?;
    cng.case = NcryptCase::UnmeasuredExport.into();
    let request = Export { kind: kind.as_deref(), room: room(out, length), flags };
    let output = state.keys.export(handle, request).ok_or_else(unmeasured)?;
    cng.give(output, (out, result))
}

/// `NCryptSignHash(鍵, padding info, ハッシュ, 大きさ, 署名の出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: NULL の大きさの出力先、[`sake_cng_core::ncrypt::NcryptKeys::sign`] の拒むもの、書けない出力先は `Refused`
/// - 後: sign の答えを書く。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sign_hash(
    mut view: View<'_>,
    (ObjectHandle(handle), padding, hash, hash_length, out, length, result, Flags(flags)): (ObjectHandle, PaddingAt, Va, Capacity, Va, Capacity, Va, Flags),
) -> Result<Answer, Halt> {
    let unmeasured = || refused(NcryptCase::UnmeasuredSign);
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredSign);
    if !state.keys.holds(handle) {
        return Ok(Answer::new(INVALID_HANDLE));
    }
    if result.get() == 0 {
        return Err(unmeasured());
    }
    let form = state.keys.info_form(Flagged { handle, flags });
    let (padding, hash) = cng.signed_input(form, (padding, hash, hash_length))?;
    let seed = if state.keys.signs(handle) { seed(Stream::KeyStorage, &mut state.randoms) } else { [0; 32] };
    let request = Signing { padding, flags, hash: &hash, room: room(out, length) };
    let answer = state.keys.sign(handle, request, seed).ok_or_else(unmeasured)?;
    answered(&mut cng, answer, (out, result))
}

/// `NCryptVerifySignature(鍵, padding info, ハッシュ, 大きさ, 署名, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: [`sake_cng_core::ncrypt::NcryptKeys::verify`] の拒むものは `Refused`
/// - 後: verify の答え @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn verify_signature(
    mut view: View<'_>,
    (ObjectHandle(handle), padding, hash, hash_length, signature, signature_length, Flags(flags)): (ObjectHandle, PaddingAt, Va, Capacity, Va, Capacity, Flags),
) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredVerify);
    if !state.keys.holds(handle) {
        return Ok(Answer::new(INVALID_HANDLE));
    }
    let form = state.keys.info_form(Flagged { handle, flags });
    let (padding, hash) = cng.signed_input(form, (padding, hash, hash_length))?;
    let signature = cng.bytes_at(signature, signature_length)?;
    let request = Verification { padding, flags, hash: &hash, signature: &signature };
    let status = state.keys.verify(handle, request).ok_or_else(|| refused(NcryptCase::UnmeasuredVerify))?;
    Ok(Answer::new(status))
}
