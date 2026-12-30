//! 暗号のサービス (advapi32 の `CryptAcquireContextA`・`CryptAcquireContextW`・`CryptCreateHash`・`CryptHashData`・
//! `CryptGetHashParam`・`CryptDestroyHash`・`CryptGenRandom`・`CryptReleaseContext`) の MD5・SHA-1 と乱数、RC4 の鍵 ([`key`])。
//!
//! 規則は Windows 実機 (guest/cryptmd5.golden・guest/crypta.golden・guest/cryptw.golden) で測った。ハンドルの値は Windows では確保したメモリの番地で、開いていない値を渡す
//! 使い方 (閉じた後の値も) は Windows の答えが決まらないので止める。

use sake::win::portable::WordOut;

use sake::win::ctx::Capacity;
use sake::win::args::{AlgorithmId, Flags, Hcrypt, InfoClass};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::Advapi32;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::cases::Advapi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use self::digest::{Algorithm, Hashing};
use self::key::{crypt_decrypt, crypt_derive_key, crypt_destroy_key, crypt_encrypt, crypt_get_key_param};
use self::public_key::{crypt_export_key, crypt_import_key, crypt_verify_signature_a, crypt_verify_signature_w};
use self::private_key::{crypt_gen_key, crypt_get_user_key, crypt_sign_hash_a, crypt_sign_hash_w};
use self::provider::{crypt_acquire_context_a, crypt_acquire_context_w, crypt_gen_random, gen_random};

mod digest;
mod key;
mod private_key;
mod provider;
mod public_key;
mod state;

pub use state::Crypt;
use state::{AnyKey, Bad, Held, Room, room_for};


/// 暗号のサービスの関数。
pub static APIS: [Api; 22] = [
    api!(Advapi32, "SystemFunction036", portable gen_random),
    api!(Advapi32, "CryptAcquireContextA", portable crypt_acquire_context_a, loads CryptProvider),
    api!(Advapi32, "CryptAcquireContextW", portable crypt_acquire_context_w, loads CryptProvider),
    api!(Advapi32, "CryptGenRandom", portable crypt_gen_random),
    api!(Advapi32, "CryptReleaseContext", portable crypt_release_context),
    api!(Advapi32, "CryptCreateHash", portable crypt_create_hash),
    api!(Advapi32, "CryptHashData", portable crypt_hash_data),
    api!(Advapi32, "CryptGetHashParam", portable crypt_get_hash_param),
    api!(Advapi32, "CryptDestroyHash", portable crypt_destroy_hash),
    api!(Advapi32, "CryptDeriveKey", portable crypt_derive_key),
    api!(Advapi32, "CryptEncrypt", portable crypt_encrypt),
    api!(Advapi32, "CryptDecrypt", portable crypt_decrypt),
    api!(Advapi32, "CryptGetKeyParam", portable crypt_get_key_param),
    api!(Advapi32, "CryptDestroyKey", portable crypt_destroy_key),
    api!(Advapi32, "CryptImportKey", portable crypt_import_key),
    api!(Advapi32, "CryptExportKey", portable crypt_export_key),
    api!(Advapi32, "CryptVerifySignatureA", portable crypt_verify_signature_a),
    api!(Advapi32, "CryptVerifySignatureW", portable crypt_verify_signature_w),
    api!(Advapi32, "CryptGenKey", portable crypt_gen_key),
    api!(Advapi32, "CryptGetUserKey", portable crypt_get_user_key),
    api!(Advapi32, "CryptSignHashA", portable crypt_sign_hash_a),
    api!(Advapi32, "CryptSignHashW", portable crypt_sign_hash_w),
];

/// CryptReleaseContext の、測った 0 でない旗。
const RELEASE_FLAG: u32 = 1;
/// HP_ALGID・HP_HASHVAL・HP_HASHSIZE。
const HP_ALGID: u32 = 1;
const HP_HASHVAL: u32 = 2;
const HP_HASHSIZE: u32 = 4;
/// 提供者にハンドルを作らせる関数の初めの確かめ。続けられなければ、そのまま返す答え。
///
/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者なら `End`
/// - 後: 開いている提供者と NULL でない受け取り先は `None`。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptgen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hcrypt, WordOut) -> Result<Option<Reply>, End>)]
fn refused_maker(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, provider: Hcrypt, out: WordOut) -> Result<Option<Reply>, End> {
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, api).map(Some);
    }
    if out.at().get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE).map(Some);
    }
    Ok(None)
}

/// 新しいハンドル `handle` を受け取り先 `out` へ書いた答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ハンドルを書いて TRUE。書けなければ access violation @test(sake::guests cryptmd5::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, WordOut, u32) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, out: WordOut, handle: u32) -> Result<Reply, End> {
    match ctx.write_or_raise(out.at(), &out.encoded(handle))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// `held` を開いて受け取り先へ書く。プロセスの最初の一度は最後のエラーを 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, WordOut, Held) -> Result<Reply, End>)]
fn hand_out_first(ctx: &mut Ctx<'_, '_, Advapi32>, out: WordOut, held: Held) -> Result<Reply, End> {
    let crypt = &mut ctx.dll_mut().crypt;
    let handle = crypt.open(held)?;
    if !core::mem::replace(&mut crypt.hashed, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    hand_out(ctx, out, handle)
}

/// # 契約
/// - 拒む: 0 と 1 でない旗、[`Bad::answer`] の拒むハンドル、ハッシュを閉じていない提供者なら `End`
/// - 後: 提供者を閉じて TRUE (最後のエラーは変えない)。旗 1 は閉じた上で NTE_BAD_FLAGS で FALSE。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。提供者は旗 1 のときだけ閉じている
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Flags)) -> Result<Reply, End>)]
fn crypt_release_context(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, flags): (Hcrypt, Flags)) -> Result<Reply, End> {
    const API: &str = "CryptReleaseContext";
    if !matches!(flags.0, 0 | RELEASE_FLAG) {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    let held = &ctx.dll().crypt.held;
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, API);
    }
    if held.values().any(|held| matches!(held, Held::Hash { provider: owner, .. } | Held::Key { provider: owner, .. } | Held::PublicKey { provider: owner, .. } | Held::PrivateKey { provider: owner, .. } if *owner == provider.0)) {
        return Err(unsupported(API, Advapi32Case::ReleaseWithOpenObject));
    }
    ctx.dll_mut().crypt.held.remove(&provider.0);
    ctx.dll_mut().crypt.containers.remove(&provider.0);
    if flags.0 == RELEASE_FLAG {
        return ctx.fail(WinError::BAD_FLAGS, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者、CALG_MD5 と CALG_SHA1 でない種類、鍵、0 でない旗なら `End`
/// - 後: 空のハッシュのハンドルを書いて TRUE。最後のエラーはプロセスの最初の成功だけが 0 にし、他は変えない。NULL の提供者は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Reply, End>)]
fn crypt_create_hash(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, alg, key, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Reply, End> {
    const API: &str = "CryptCreateHash";
    let Some(algorithm) = Algorithm::of(alg.0).filter(|_| key.0 == 0) else {
        return Err(unsupported(API, Advapi32Case::OtherHashAlgorithm));
    };
    if flags.0 != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, API);
    }
    hand_out_first(ctx, out, Held::Hash { provider: provider.0, hashing: Hashing::new(algorithm) })
}

/// # 契約
/// - 拒む: 0 でない旗、[`Bad::answer`] の拒むハンドルなら `End`
/// - 後: データを足して TRUE (大きさ 0 は番地も状態も見ない。最後のエラーは変えない)。値を取り出した後の 0 でない大きさは NTE_BAD_HASH_STATE で FALSE。読めなければ access violation。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書くか読む途中で止まる。ハッシュは変えない
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Va, Capacity, Flags)) -> Result<Reply, End>)]
fn crypt_hash_data(ctx: &mut Ctx<'_, '_, Advapi32>, (hash, data, size, flags): (Hcrypt, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "CryptHashData";
    if flags.0 != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    match ctx.dll_mut().crypt.hash(hash.0) {
        Err(bad) => return bad.answer(ctx, API),
        Ok(_) if size.0 == 0 => return Ok(Reply::Return(TRUE)),
        Ok(hashing) if hashing.finished() => return ctx.fail(WinError::BAD_HASH_STATE, FALSE),
        Ok(_) => {}
    }
    let at = ctx.at();
    let bytes = match abi::read_vec(ctx.process(), ctx.env(), data, usize::try_from(size.0).map_err(|_| state("データの長さ"))?).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if let Ok(hashing) = ctx.dll_mut().crypt.hash(hash.0) {
        hashing.add(&bytes);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 0 でない旗、[`Bad::answer`] の拒むハンドル、HP_ALGID・HP_HASHVAL・HP_HASHSIZE でない項目なら `End`
/// - 後: 種類・値・長さ ([`Algorithm::size`]) を [`room_for`] の答えで渡し、`*size` を要る大きさにする。値を渡せたときだけ、もうデータを足せなくなる。最後のエラーは足りないときだけ ERROR_MORE_DATA で、他は変えない。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE。読み書きできなければ access violation @test(sake::guests cryptmd5::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Reply, End>)]
fn crypt_get_hash_param(ctx: &mut Ctx<'_, '_, Advapi32>, (hash, which, data, size, flags): (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "CryptGetHashParam";
    if flags.0 != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    if !matches!(which.0, HP_ALGID | HP_HASHSIZE | HP_HASHVAL) {
        return Err(unsupported(API, Advapi32Case::OtherHashParam));
    }
    let algorithm = match ctx.dll_mut().crypt.hash(hash.0) {
        Ok(hashing) => hashing.algorithm(),
        Err(bad) => return bad.answer(ctx, API),
    };
    let need = if which.0 == HP_HASHVAL { algorithm.size() } else { 4 };
    deliver(ctx, data, size, need, |ctx| {
        Ok(match (which.0, ctx.dll_mut().crypt.hash(hash.0)) {
            (HP_HASHVAL, Ok(hashing)) => hashing.value(),
            (HP_ALGID, _) => algorithm.id().to_le_bytes().to_vec(),
            (_, _) => algorithm.size().to_le_bytes().to_vec(),
        })
    })
}

/// 長さ `need` の値 `value` を、大きさを `size` に持つ受け取り先 `data` へ [`room_for`] の答えで渡す。`value` は書くときだけ作る。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, Va, u32, _) -> Result<Reply, End>)]
fn deliver(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    data: Va,
    size: Va,
    need: u32,
    value: impl FnOnce(&mut Ctx<'_, '_, Advapi32>) -> Result<Vec<u8>, End>,
) -> Result<Reply, End> {
    let room = match ctx.read_or_raise::<[u8; 4]>(size)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let answer = room_for(data.get(), room, need);
    if answer == Room::Write {
        let value = value(ctx)?;
        if let Err(reply) = ctx.write_or_raise(data, &value)? {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(size, &need.to_le_bytes())? {
        return Ok(reply);
    }
    match answer {
        Room::Write | Room::Ask => Ok(Reply::Return(TRUE)),
        Room::Short => ctx.fail(WinError::MORE_DATA, FALSE),
    }
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒むハンドルなら `End`
/// - 後: ハッシュを閉じて TRUE (最後のエラーは変えない)。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。ハッシュは変えない
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt,)) -> Result<Reply, End>)]
fn crypt_destroy_hash(ctx: &mut Ctx<'_, '_, Advapi32>, (hash,): (Hcrypt,)) -> Result<Reply, End> {
    let found = ctx.dll_mut().crypt.hash(hash.0).map(|_| ());
    destroy(ctx, "CryptDestroyHash", hash, found)
}

/// 確かめた `found` のハンドル `handle` を閉じて TRUE。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hcrypt, Result<(), Bad>) -> Result<Reply, End>)]
fn destroy(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, handle: Hcrypt, found: Result<(), Bad>) -> Result<Reply, End> {
    if let Err(bad) = found {
        return bad.answer(ctx, api);
    }
    ctx.dll_mut().crypt.held.remove(&handle.0);
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
