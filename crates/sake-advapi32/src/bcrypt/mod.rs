//! bcrypt の乱数の提供者と公開鍵。乱数の引数の確かめと提供者のハンドルの表は [`sake_advapi32_core::bcrypt`]、
//! 鍵の並び・署名の確かめ・鍵の表は [`sake_cng_core`]。
//!
//! 乱数の源は `CryptGenRandom` と同じ番号の SHA-1 で、番号の範囲を分けて、ほかの乱数と同じ並びにならないようにする。

use sake::win::portable::HandleOut;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Capacity, Flags};
use sake::word_args;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake_advapi32_core::bcrypt::{Kind, NOT_SUPPORTED, Providers, SUCCESS, open_status, random_status};
use sake_cng_core::Named;
use sake_cng_core::hashing::{self, Provider};
use sake_save::Save;

pub mod cases;
mod hashes;
mod keys;

use crate::cng_guest::{Refusal, name_at};
use cases::BcryptCase;

word_args! {
    u32, std::convert::identity;
    /// アルゴリズムの提供者のハンドル (BCRYPT_ALG_HANDLE)。
    AlgorithmHandle,
    /// ハッシュのハンドル (BCRYPT_HASH_HANDLE)。
    HashHandle,
}

/// bcrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Bcrypt {
    /// 開いた提供者。
    #[save(1)]
    providers: Providers,
    /// 今までに渡した乱数の塊の数。
    #[save(2)]
    randoms: u64,
    /// 公開鍵の提供者と鍵。
    #[save(3, absent = Default::default())]
    keys: sake_cng_core::Keys,
    /// ハッシュの提供者とハッシュ。
    #[save(4, absent = Default::default())]
    hashes: sake_cng_core::hashing::Hashes,
}

sake::win::leaf::leaf!(Bcrypt, Bcrypt);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 15] = [
    api!(Bcrypt, "BCryptCloseAlgorithmProvider", portable close_algorithm_provider),
    api!(Bcrypt, "BCryptCreateHash", hashes::create_hash),
    api!(Bcrypt, "BCryptDestroyHash", portable hashes::destroy_hash),
    api!(Bcrypt, "BCryptDestroyKey", keys::destroy_key),
    api!(Bcrypt, "BCryptExportKey", keys::export_key),
    api!(Bcrypt, "BCryptFinalizeKeyPair", keys::finalize_key_pair),
    api!(Bcrypt, "BCryptFinishHash", portable hashes::finish_hash),
    api!(Bcrypt, "BCryptGenRandom", gen_random),
    api!(Bcrypt, "BCryptGenerateKeyPair", keys::generate_key_pair),
    api!(Bcrypt, "BCryptGetProperty", portable hashes::get_property),
    api!(Bcrypt, "BCryptHashData", portable hashes::hash_data),
    api!(Bcrypt, "BCryptImportKeyPair", keys::import_key_pair),
    api!(Bcrypt, "BCryptOpenAlgorithmProvider", portable open_algorithm_provider),
    api!(Bcrypt, "BCryptSignHash", keys::sign_hash),
    api!(Bcrypt, "BCryptVerifySignature", keys::verify_signature),
];

impl sake::win::ctx::SetsLastError for Bcrypt {}

/// 番号の範囲の始まり (`CryptGenRandom`・`ProcessPrng` の番号と重ならない)。
const FIRST: u64 = 1 << 62;

/// `BCryptOpenAlgorithmProvider(ハンドルの出力先, アルゴリズム, 提供者, 旗)`。
///
/// # 契約
/// - 拒む: [`open_status`] の拒むもの、読めない名前、書けない出力先は `Unsupported`
/// - 後: [`open_status`] が成功ならハンドルを開いて書き、他は何も書かずその答え。成功は bcryptprimitives を読み込む @test(sake::guests bcryptrng::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを開いた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn open_algorithm_provider(ctx: &mut Ctx<'_, '_, Bcrypt>, (out, algorithm, provider, Flags(flags)): (HandleOut, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptOpenAlgorithmProvider";
    let algorithm = name_at(ctx, Refusal { api: API, case: BcryptCase::UnreadableName.into() }, algorithm)?;
    let provider = name_at(ctx, Refusal { api: API, case: BcryptCase::UnreadableName.into() }, provider)?;
    // ハッシュの提供者は、出力先があり、提供者が NULL で、旗が 0 か HMAC の呼び方を測った。
    let hashed = algorithm.as_deref().and_then(sake_cng_core::Hash::named).filter(|_| out.at().get() != 0 && provider.is_none() && flags & !hashing::HMAC == 0);
    let named = if hashed.is_some() { None } else { algorithm.as_deref().and_then(sake_cng_core::algorithm_named) };
    let (status, public) = match named {
        // 公開鍵の提供者は、出力先があり、提供者が NULL で、旗が 0 の呼び方を測った。
        Some(named) if out.at().get() != 0 && provider.is_none() && flags == 0 => match named {
            Named::Known(public) => (SUCCESS, Some(public)),
            Named::OtherCase => (NOT_SUPPORTED, None),
        },
        Some(_) => return Err(unsupported(API, BcryptCase::UnmeasuredAlgorithm)),
        None if hashed.is_some() => (SUCCESS, None),
        None => (open_status(algorithm.as_deref(), provider.as_deref(), flags, out.at().get() != 0).ok_or(unsupported(API, BcryptCase::UnmeasuredAlgorithm))?, None),
    };
    if status == SUCCESS {
        let handle = ctx.dll_mut().providers.open().ok_or(unsupported(API, BcryptCase::HandlesExhausted))?;
        if abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(handle)).or_fault()?.is_err() {
            return Err(unsupported(API, BcryptCase::UnwritableHandle));
        }
        if let Some(public) = public {
            ctx.dll_mut().keys.opened(handle, public);
        }
        if let Some(hash) = hashed {
            ctx.dll_mut().hashes.opened(handle, Provider { hash, keyed: flags == hashing::HMAC });
        }
        ctx.parts().1.deeds.mark(Deed::RandomProvider);
    }
    Ok(Reply::Return(status))
}

/// `BCryptGenRandom(ハンドル, 入れ物, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: [`random_status`] の拒むもの、書けない入れ物は `Unsupported`
/// - 後: [`random_status`] が成功なら大きさのバイトの乱数を書き、他は何も書かずその答え @test(sake::guests bcryptrng::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。乱数の番号は書けた後で進める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn gen_random(ctx: &mut Ctx<'_, '_, Bcrypt>, (AlgorithmHandle(handle), buffer, length, Flags(flags)): (AlgorithmHandle, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptGenRandom";
    let kind = ctx.dll().providers.kind(handle);
    if ctx.dll().keys.algorithm(handle).is_some() || ctx.dll().hashes.provider(handle).is_some() {
        return Err(unsupported(API, BcryptCase::RandomFromPublicKeyProvider));
    }
    let status = random_status(kind, flags, buffer.get() != 0).ok_or(unsupported(API, BcryptCase::UnknownHandle))?;
    if status == SUCCESS {
        let (bytes, taken) = crate::crypt::random_bytes(sake::guest::host_len(length.0), FIRST.wrapping_add(ctx.dll().randoms));
        if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
            return Err(unsupported(API, BcryptCase::UnwritableRandom));
        }
        ctx.dll_mut().randoms = ctx.dll().randoms.wrapping_add(taken);
        if kind == Kind::Null {
            ctx.parts().1.deeds.mark(Deed::RandomProvider);
        }
    }
    Ok(Reply::Return(status))
}

/// `BCryptCloseAlgorithmProvider(ハンドル, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドルは `Unsupported`
/// - 後: [`Providers::close`] の答え。旗は読まない @test(sake::guests bcryptrng::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を変えた後で止まることは無い
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn close_algorithm_provider(ctx: &mut Ctx<'_, '_, Bcrypt>, (AlgorithmHandle(handle), _flags): (AlgorithmHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptCloseAlgorithmProvider";
    let status = ctx.dll_mut().providers.close(handle).ok_or(unsupported(API, BcryptCase::UnknownHandle))?;
    ctx.dll_mut().keys.closed(handle);
    ctx.dll_mut().hashes.closed(handle);
    Ok(Reply::Return(status))
}

sake::portable_low!(AlgorithmHandle);

sake::portable_low!(HashHandle);
