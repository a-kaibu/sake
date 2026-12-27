//! 暗号のサービス (advapi32 の `CryptAcquireContextA`・`CryptAcquireContextW`・`CryptCreateHash`・`CryptHashData`・
//! `CryptGetHashParam`・`CryptDestroyHash`・`CryptGenRandom`・`CryptReleaseContext`) の MD5・SHA-1 と乱数、RC4 の鍵 ([`key`])。
//!
//! 規則は Windows 実機 (guest/cryptmd5.golden・guest/crypta.golden・guest/cryptw.golden) で測った。ハンドルの値は Windows では確保したメモリの番地で、開いていない値を渡す
//! 使い方 (閉じた後の値も) は Windows の答えが決まらないので止める。

use sake_save::Save;
use sake_ordered::BTreeMap;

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
use sake_advapi32_core::key::Rc4Key;
use sake_advapi32_core::public_key::RsaPublic;
use self::private_key::{crypt_gen_key, crypt_get_user_key, crypt_sign_hash_a, crypt_sign_hash_w};
use sake_advapi32_core::private_key::{RsaPrivate, Spec};
use self::provider::{crypt_acquire_context_a, crypt_acquire_context_w, crypt_gen_random, gen_random};

mod digest;
mod key;
mod private_key;
mod provider;
mod public_key;

pub(crate) use provider::random_bytes;

/// 暗号のサービスの関数。
pub static APIS: [Api; 22] = [
    api!(Advapi32, "SystemFunction036", portable gen_random),
    api!(Advapi32, "CryptAcquireContextA", crypt_acquire_context_a, loads CryptProvider),
    api!(Advapi32, "CryptAcquireContextW", crypt_acquire_context_w, loads CryptProvider),
    api!(Advapi32, "CryptGenRandom", crypt_gen_random),
    api!(Advapi32, "CryptReleaseContext", crypt_release_context),
    api!(Advapi32, "CryptCreateHash", crypt_create_hash),
    api!(Advapi32, "CryptHashData", crypt_hash_data),
    api!(Advapi32, "CryptGetHashParam", crypt_get_hash_param),
    api!(Advapi32, "CryptDestroyHash", crypt_destroy_hash),
    api!(Advapi32, "CryptDeriveKey", crypt_derive_key),
    api!(Advapi32, "CryptEncrypt", crypt_encrypt),
    api!(Advapi32, "CryptDecrypt", crypt_decrypt),
    api!(Advapi32, "CryptGetKeyParam", crypt_get_key_param),
    api!(Advapi32, "CryptDestroyKey", crypt_destroy_key),
    api!(Advapi32, "CryptImportKey", crypt_import_key),
    api!(Advapi32, "CryptExportKey", crypt_export_key),
    api!(Advapi32, "CryptVerifySignatureA", crypt_verify_signature_a),
    api!(Advapi32, "CryptVerifySignatureW", crypt_verify_signature_w),
    api!(Advapi32, "CryptGenKey", crypt_gen_key),
    api!(Advapi32, "CryptGetUserKey", crypt_get_user_key),
    api!(Advapi32, "CryptSignHashA", crypt_sign_hash_a),
    api!(Advapi32, "CryptSignHashW", crypt_sign_hash_w),
];

/// CryptReleaseContext の、測った 0 でない旗。
const RELEASE_FLAG: u32 = 1;
/// HP_ALGID・HP_HASHVAL・HP_HASHSIZE。
const HP_ALGID: u32 = 1;
const HP_HASHVAL: u32 = 2;
const HP_HASHSIZE: u32 = 4;
/// 提供者とハッシュのハンドルの最初の値と間隔。
const FIRST_HANDLE: u32 = 0x00C0_0008;
const HANDLE_STEP: u32 = 8;

/// ハンドルの指すもの。
#[derive(Clone, Debug, Save)]
enum Held {
    /// 提供者。
    #[save(1)]
    Provider,
    /// 提供者 `provider` のハッシュ。
    #[save(2)]
    Hash {
        /// 作った提供者のハンドル。
        #[save(1)]
        provider: u32,
        /// 取っているハッシュ。
        #[save(2)]
        hashing: Hashing,
    },
    /// 提供者 `provider` の RC4 の鍵。
    #[save(3)]
    Key {
        /// 作った提供者のハンドル。
        #[save(1)]
        provider: u32,
        /// 鍵と暗号の列。
        #[save(2)]
        key: Box<Rc4Key>,
    },
    /// 提供者 `provider` の RSA の公開鍵。
    #[save(4)]
    PublicKey {
        /// 作った提供者のハンドル。
        #[save(1)]
        provider: u32,
        /// 公開鍵。
        #[save(2)]
        key: RsaPublic,
    },
    /// 提供者 `provider` の RSA の鍵の組。
    #[save(5)]
    PrivateKey {
        /// 作った提供者のハンドル。
        #[save(1)]
        provider: u32,
        /// 鍵の組。
        #[save(2)]
        key: RsaPrivate,
    },
}

/// 提供者の鍵の入れ物 (CRYPT_VERIFYCONTEXT では提供者を閉じるまで)。
#[derive(Debug, Default, Save)]
struct Container {
    /// 鍵交換の鍵。
    #[save(1)]
    exchange: Option<RsaPrivate>,
    /// 署名の鍵。
    #[save(2)]
    signature: Option<RsaPrivate>,
}

impl Container {
    /// 使い道 `spec` の鍵の置き場。
    const fn slot(&mut self, spec: Spec) -> &mut Option<RsaPrivate> {
        match spec {
            Spec::Exchange => &mut self.exchange,
            Spec::Signature => &mut self.signature,
        }
    }
}

/// 鍵のハンドルの指すもの。
enum AnyKey<'a> {
    /// RC4 の鍵。
    Rc4(&'a Rc4Key),
    /// RSA の公開鍵。
    Public(&'a RsaPublic),
    /// RSA の鍵の組。
    Private(&'a RsaPrivate),
}

/// 開いている提供者とハッシュと鍵。
#[derive(Debug, Default, Save)]
pub struct Crypt {
    /// 開いているもの (ハンドルの値で引く)。閉じた値は使い直さない。
    #[save(1)]
    held: BTreeMap<u32, Held>,
    /// 今までに開いた数。
    #[save(2)]
    opened: u32,
    /// CryptCreateHash か CryptImportKey が一度でも成功したか (プロセスの最初の一度だけが最後のエラーを 0 にする)。
    #[save(3)]
    hashed: bool,
    /// 今までに渡した乱数の塊の数。
    #[save(4)]
    randoms: u64,
    /// 提供者のハンドルごとの鍵の入れ物。
    #[save(5, absent = BTreeMap::new())]
    containers: BTreeMap<u32, Container>,
}

impl Crypt {
    /// `handle` が開いている提供者か。
    fn is_provider(&self, handle: Hcrypt) -> bool {
        matches!(self.held.get(&handle.0), Some(Held::Provider))
    }

    /// `held` に新しいハンドルを付ける。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに尽きれば `Limit`
    /// - 後: 今まで渡していない 0 でないハンドルで `held` を引ける @test(sake::guests cryptmd5::the_default_host_matches_windows)
    /// - 変える: self.held, self.opened
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 渡す値は番号だけで、尽きたときを `Limit` にする
    #[flux_rs::spec(fn(&mut Self, Held) -> Result<u32, End>)]
    fn open(&mut self, held: Held) -> Result<u32, End> {
        let handle = self
            .opened
            .checked_mul(HANDLE_STEP)
            .and_then(|at| at.checked_add(FIRST_HANDLE))
            .ok_or(End::Limit(kome::Resource::HostMemory))?;
        self.opened = self.opened.saturating_add(1);
        self.held.insert(handle, held);
        Ok(handle)
    }

    /// ハッシュ `hash`。
    ///
    /// # 契約
    /// - 拒む: 開いているハッシュのハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: そのハッシュ @test(sake::guests cryptmd5::the_default_host_matches_windows)
    /// - 変える: self.held
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<&mut Hashing, Bad>)]
    fn hash(&mut self, hash: u32) -> Result<&mut Hashing, Bad> {
        match self.held.get_mut(&hash) {
            Some(Held::Hash { hashing, .. }) => Ok(hashing),
            Some(Held::Provider | Held::Key { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(Bad::of(hash)),
        }
    }

    /// 鍵 `handle`。
    ///
    /// # 契約
    /// - 拒む: 開いている鍵のハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: その鍵 @test(sake::guests cryptrc4::the_default_host_matches_windows)
    /// - 変える: self.held
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<&mut Box<Rc4Key>, Bad>)]
    fn key(&mut self, key: u32) -> Result<&mut Box<Rc4Key>, Bad> {
        match self.held.get_mut(&key) {
            Some(Held::Key { key, .. }) => Ok(key),
            Some(Held::Provider | Held::Hash { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(Bad::of(key)),
        }
    }

    /// 鍵 `handle` (種類を問わない)。
    ///
    /// # 契約
    /// - 拒む: 開いている鍵のハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: その鍵 @test(sake::guests cryptrsa::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<AnyKey, Bad>)]
    fn any_key(&self, key: u32) -> Result<AnyKey<'_>, Bad> {
        match self.held.get(&key) {
            Some(Held::Key { key, .. }) => Ok(AnyKey::Rc4(key)),
            Some(Held::PublicKey { key, .. }) => Ok(AnyKey::Public(key)),
            Some(Held::PrivateKey { key, .. }) => Ok(AnyKey::Private(key)),
            Some(Held::Provider | Held::Hash { .. }) | None => Err(Bad::of(key)),
        }
    }
}

/// 開いていないハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bad {
    /// NULL (ERROR_INVALID_PARAMETER)。
    Null,
    /// 他の値 (Windows では関係の無いメモリの番地で、答えが決まらない)。
    Unknown,
}

impl Bad {
    /// 開いていないハンドル `handle` の扱い。
    ///
    /// # 契約
    /// - 後: 0 は `Null`、他は `Unknown` @kani(advapi_crypt_param_answers)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    const fn of(handle: u32) -> Bad {
        if handle == 0 { Bad::Null } else { Bad::Unknown }
    }

    /// `api` の答え。
    ///
    /// # 契約
    /// - 拒む: `Unknown` なら `ForeignCryptHandle`、最後のエラーを書けなければ `End`
    /// - 後: `Null` は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
    fn answer(self, ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str) -> Result<Reply, End> {
        match self {
            Bad::Null => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Bad::Unknown => Err(unsupported(api, Advapi32Case::ForeignCryptHandle)),
        }
    }
}

/// CryptGetHashParam の受け取り先への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    /// 値を書いて TRUE。
    Write,
    /// 受け取り先が NULL: 要る大きさだけを答えて TRUE。
    Ask,
    /// 足りない: 要る大きさを書いて ERROR_MORE_DATA で FALSE。
    Short,
}

/// 長さ `need` の値を、大きさ `room` の受け取り先 `data` へ渡すときの答え。
///
/// # 契約
/// - 後: `data` が NULL なら `Ask`、`room` が `need` 以上なら `Write`、他は `Short` @kani(advapi_crypt_param_answers) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と大きさはどの値でも (比べるだけ)
const fn room_for(data: u32, room: u32, need: u32) -> Room {
    if data == 0 {
        Room::Ask
    } else if room >= need {
        Room::Write
    } else {
        Room::Short
    }
}

/// 提供者にハンドルを作らせる関数の初めの確かめ。続けられなければ、そのまま返す答え。
///
/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者なら `End`
/// - 後: 開いている提供者と NULL でない受け取り先は `None`。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptgen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルと番地はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hcrypt, Va) -> Result<Option<Reply>, End>)]
fn refused_maker(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, provider: Hcrypt, out: Va) -> Result<Option<Reply>, End> {
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, api).map(Some);
    }
    if out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE).map(Some);
    }
    Ok(None)
}

/// 新しいハンドル `handle` を受け取り先 `out` へ書いた答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ハンドルを書いて TRUE。書けなければ access violation @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とハンドルはどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, u32) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, out: Va, handle: u32) -> Result<Reply, End> {
    match ctx.write_or_raise(out, &handle.to_le_bytes())? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// `held` を開いて受け取り先へ書く。プロセスの最初の一度は最後のエラーを 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, Held) -> Result<Reply, End>)]
fn hand_out_first(ctx: &mut Ctx<'_, '_, Advapi32>, out: Va, held: Held) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。提供者は旗 1 のときだけ閉じている
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, AlgorithmId, Hcrypt, Flags, Va)) -> Result<Reply, End>)]
fn crypt_create_hash(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, alg, key, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか読む途中で止まる。ハッシュは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値か大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。ハッシュは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
