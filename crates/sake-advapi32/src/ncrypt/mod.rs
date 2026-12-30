//! ncrypt の鍵の保管の提供者。開く答え・アルゴリズムの表・提供者の表は [`sake_cng_core::storage`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::portable::{HandleOut, WordOut};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::word_args;
use sake_cng_core::Placed;
use sake_cng_core::storage::{self, Enumeration, INVALID_HANDLE, INVALID_PARAMETER, NULL_REF, StorageProviders, SUCCESS};
use sake_save::Save;

pub mod cases;

pub mod keys;
mod named;
mod parameters;
pub mod properties;

use crate::cng_guest::{Refusal, name_at, pointers};
use cases::NcryptCase;
use sake_cng_core::ncrypt::{Flagged, NcryptKeys};

word_args! {
    u32, std::convert::identity;
    /// 提供者・鍵・秘密のハンドル (NCRYPT_HANDLE)。
    ObjectHandle,
}
sake::portable_low!(ObjectHandle);

/// ncrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Ncrypt {
    /// 開いた提供者。
    providers: StorageProviders,
    /// 渡した鍵。
    keys: NcryptKeys,
    /// 使った乱数の数。
    randoms: u64,
}

sake::win::leaf::leaf!(Ncrypt, Ncrypt);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 22] = [
    api!(Ncrypt, "NCryptCreatePersistedKey", portable keys::create_persisted_key),
    api!(Ncrypt, "NCryptDecrypt", portable keys::decrypt),
    api!(Ncrypt, "NCryptDeleteKey", portable delete_key),
    api!(Ncrypt, "NCryptDeriveKey", portable keys::derive_key),
    api!(Ncrypt, "NCryptEncrypt", portable keys::encrypt),
    api!(Ncrypt, "NCryptEnumAlgorithms", portable enum_algorithms),
    api!(Ncrypt, "NCryptEnumKeys", portable named::enum_keys),
    api!(Ncrypt, "NCryptEnumStorageProviders", portable properties::enum_storage_providers),
    api!(Ncrypt, "NCryptExportKey", portable keys::export_key),
    api!(Ncrypt, "NCryptFinalizeKey", portable keys::finalize_key),
    api!(Ncrypt, "NCryptFreeBuffer", portable free_buffer),
    api!(Ncrypt, "NCryptFreeObject", portable free_object),
    api!(Ncrypt, "NCryptGetProperty", portable properties::get_property),
    api!(Ncrypt, "NCryptImportKey", portable keys::import_key),
    api!(Ncrypt, "NCryptIsAlgSupported", portable is_alg_supported),
    api!(Ncrypt, "NCryptIsKeyHandle", portable is_key_handle),
    api!(Ncrypt, "NCryptOpenKey", portable named::open_key),
    api!(Ncrypt, "NCryptOpenStorageProvider", portable open_storage_provider),
    api!(Ncrypt, "NCryptSecretAgreement", portable keys::secret_agreement),
    api!(Ncrypt, "NCryptSetProperty", portable properties::set_property),
    api!(Ncrypt, "NCryptSignHash", portable keys::sign_hash),
    api!(Ncrypt, "NCryptVerifySignature", portable keys::verify_signature),
];

impl sake::win::ctx::SetsLastError for Ncrypt {}

/// `at` に語 `word` を書く。
///
/// # 契約
/// - 拒む: 書けない番地は `Unsupported`
/// - 後: 4 バイトを書く @test(sake::guests ncrypt::the_default_host_matches_windows)
fn put(ctx: &mut Ctx<'_, '_, Ncrypt>, api: &'static str, at: Va, word: u32) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), at, &word.to_le_bytes()).or_fault()?.is_err() {
        return Err(unsupported(api, NcryptCase::UnwritableOutput));
    }
    Ok(())
}

/// ハンドルの出力先 `out` に `handle` を、呼んだ幅で書く。
///
/// # 契約
/// - 拒む: 書けない番地は `Unsupported`
/// - 後: 32 ビットは 4 バイト、x64 は 8 バイトを書く @test(sake::guests x64ncrypt::the_default_host_matches_windows)
fn give_handle(ctx: &mut Ctx<'_, '_, Ncrypt>, api: &'static str, out: HandleOut, handle: u32) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(handle)).or_fault()?.is_err() {
        return Err(unsupported(api, NcryptCase::UnwritableOutput));
    }
    Ok(())
}

/// 番地の出力先 `out` に `pointer` を、呼んだ幅で書く。
///
/// # 契約
/// - 拒む: 書けない番地は `Unsupported`
/// - 後: 32 ビットは 4 バイト、x64 は 8 バイトを書く @test(sake::guests x64ncrypt::the_default_host_matches_windows)
fn give_pointer(ctx: &mut Ctx<'_, '_, Ncrypt>, api: &'static str, out: WordOut, pointer: u32) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(pointer)).or_fault()?.is_err() {
        return Err(unsupported(api, NcryptCase::UnwritableOutput));
    }
    Ok(())
}

/// `NCryptOpenStorageProvider(提供者の出力先, 名前, 旗)`。
///
/// # 契約
/// - 拒む: 読めない名前、書けない出力先は `Unsupported`
/// - 後: 出力先が NULL なら INVALID_PARAMETER。他は [`storage::open_status`] の答えで、成功はハンドルを、失敗は 0 を書く。
///   最後のエラーは、成功なら 0 @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを開いた後で書けずに止まる
fn open_storage_provider(ctx: &mut Ctx<'_, '_, Ncrypt>, (out, name, Flags(flags)): (HandleOut, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptOpenStorageProvider";
    if out.at().get() == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = name_at(ctx, Refusal { api: API, case: NcryptCase::UnreadableName.into() }, name)?;
    let status = storage::open_status(name.as_deref(), flags);
    let handle = if status == SUCCESS { ctx.dll_mut().providers.open().ok_or(unsupported(API, NcryptCase::HandlesExhausted))? } else { 0 };
    give_handle(ctx, API, out, handle)?;
    if status == SUCCESS {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(status))
}

/// `NCryptFreeObject(ハンドル)`。
///
/// # 契約
/// - 拒む: 鍵でなければ [`StorageProviders::free`] の拒むもの
/// - 後: 鍵は放して SUCCESS、他は [`StorageProviders::free`] @test(sake::guests ncrypt::the_default_host_matches_windows) @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を変えた後で止まることは無い
fn free_object(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(handle),): (ObjectHandle,)) -> Result<Reply, End> {
    const API: &str = "NCryptFreeObject";
    if ctx.dll_mut().keys.free(handle) {
        return Ok(Reply::Return(SUCCESS));
    }
    if ctx.dll().keys.released(handle) {
        return Ok(Reply::Return(INVALID_HANDLE));
    }
    let status = ctx.dll_mut().providers.free(handle).ok_or(unsupported(API, NcryptCase::UnknownHandle))?;
    Ok(Reply::Return(status))
}

/// `NCryptDeleteKey(鍵, 旗)`。
///
/// # 契約
/// - 後: [`NcryptKeys::delete`] @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を変えた後で止まることは無い
fn delete_key(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(handle), Flags(flags)): (ObjectHandle, Flags)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll_mut().keys.delete(Flagged { handle, flags })))
}

/// `NCryptIsKeyHandle(ハンドル)`。
///
/// # 契約
/// - 後: 放していない鍵なら 1、他は 0 @test(sake::guests ncrypt::the_default_host_matches_windows) @test(sake::guests ncryptkey::the_default_host_matches_windows)
fn is_key_handle(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(handle),): (ObjectHandle,)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(ctx.dll().keys.holds(handle))))
}

/// `NCryptIsAlgSupported(提供者, アルゴリズム, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない NULL でない提供者、読めない名前は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の名前は NULL_REF、他は [`storage::supported_status`] @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn is_alg_supported(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(provider), name, Flags(flags)): (ObjectHandle, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptIsAlgSupported";
    if let Some(refused) = refused_provider(ctx, API, provider)? {
        return Ok(refused);
    }
    let Some(name) = name_at(ctx, Refusal { api: API, case: NcryptCase::UnreadableName.into() }, name)? else { return Ok(Reply::Return(NULL_REF)) };
    Ok(Reply::Return(storage::supported_status(&name, flags)))
}

/// 提供者と鍵の出力先のどちらかが使えなければ、その答え。
///
/// # 契約
/// - 拒む: [`refused_provider`] の拒むもの
/// - 後: 提供者の答えが先で、次に NULL の出力先は INVALID_PARAMETER、他は `None` @test(sake::guests ncryptkey::the_default_host_matches_windows)
fn refused_key_call(ctx: &Ctx<'_, '_, Ncrypt>, api: &'static str, (provider, out): (u32, HandleOut)) -> Result<Option<Reply>, End> {
    Ok(match refused_provider(ctx, api, provider)? {
        Some(refused) => Some(refused),
        None if out.at().get() == 0 => Some(Reply::Return(INVALID_PARAMETER)),
        None => None,
    })
}

/// 提供者 `handle` が使えなければ、その答え。
///
/// # 契約
/// - 拒む: 開いていない NULL でないハンドルは `Unsupported`
/// - 後: NULL は INVALID_HANDLE、開いていれば `None` @test(sake::guests ncrypt::the_default_host_matches_windows)
fn refused_provider(ctx: &Ctx<'_, '_, Ncrypt>, api: &'static str, handle: u32) -> Result<Option<Reply>, End> {
    if handle == 0 {
        return Ok(Some(Reply::Return(INVALID_HANDLE)));
    }
    if !ctx.dll().providers.holds(handle) {
        return Err(unsupported(api, NcryptCase::UnknownHandle));
    }
    Ok(None)
}

/// `NCryptEnumAlgorithms(提供者, 操作, 数の出力先, 並びの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない NULL でない提供者、尽きたヒープ、書けない出力先は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER (どちらも何も書かない)。[`storage::listed`] の失敗は
///   数と並びに 0 を書き、成功はヒープに並びを作って書く @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを確保した後で書けずに止まる
fn enum_algorithms(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(provider), Flags(operations), count, list, Flags(flags)): (ObjectHandle, Flags, Va, WordOut, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptEnumAlgorithms";
    if let Some(refused) = refused_provider(ctx, API, provider)? {
        return Ok(refused);
    }
    if count.get() == 0 || list.at().get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let rows = match storage::listed(Enumeration { operations, flags }) {
        Ok(rows) => rows,
        Err(status) => {
            put(ctx, API, count, 0)?;
            give_pointer(ctx, API, list, 0)?;
            return Ok(Reply::Return(status));
        }
    };
    let pointers = pointers(list.width());
    publish(ctx, API, Listing { rows: rows.len(), made: |base| storage::listing(&rows, Placed { base, pointers }) }, (count, list))
}

/// ヒープに置く並び: 行の数と、置く番地から並びを作る関数。
struct Listing<F: Fn(u32) -> Option<Vec<u8>>> {
    /// 行の数。
    rows: usize,
    /// 番地 `base` に置く並び。
    made: F,
}

/// 並び `listing` をプロセスのヒープに置き、数と番地を書いて SUCCESS。
///
/// # 契約
/// - 拒む: 尽きたヒープ、書けない出力先は `Unsupported`
/// - 後: ヒープの並びの番地と行の数を書く @test(sake::guests ncrypt::the_default_host_matches_windows) @test(sake::guests ncryptprop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを確保した後で書けずに止まる
fn publish<F: Fn(u32) -> Option<Vec<u8>>>(ctx: &mut Ctx<'_, '_, Ncrypt>, api: &'static str, listing: Listing<F>, (count, list): (Va, WordOut)) -> Result<Reply, End> {
    let exhausted = || unsupported(api, NcryptCase::HeapExhausted);
    let size = (listing.made)(0).and_then(|bytes| u32::try_from(bytes.len()).ok()).ok_or_else(exhausted)?;
    let block = ctx.heap_alloc(size)?.ok_or_else(exhausted)?;
    let bytes = (listing.made)(block).ok_or_else(exhausted)?;
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, NcryptCase::UnwritableOutput));
    }
    let number = u32::try_from(listing.rows).map_err(|_| exhausted())?;
    put(ctx, api, count, number)?;
    give_pointer(ctx, api, list, block)?;
    Ok(Reply::Return(SUCCESS))
}

/// `NCryptFreeBuffer(番地)`。
///
/// # 契約
/// - 拒む: ヒープで確保していない番地は `Unsupported`
/// - 後: NULL は何もせず、他はヒープへ返す。答えは SUCCESS @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 返した後で止まることは無い
fn free_buffer(ctx: &mut Ctx<'_, '_, Ncrypt>, (at,): (Va,)) -> Result<Reply, End> {
    const API: &str = "NCryptFreeBuffer";
    ctx.dll_mut().keys.end_walk(at.get());
    if at.get() != 0 && !ctx.heap_free(at.get()) {
        return Err(unsupported(API, NcryptCase::UnknownBuffer));
    }
    Ok(Reply::Return(SUCCESS))
}
