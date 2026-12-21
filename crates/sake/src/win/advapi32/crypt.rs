//! 暗号のサービス (advapi32 の `CryptAcquireContextW`・`CryptCreateHash`・`CryptHashData`・`CryptGetHashParam`・
//! `CryptDestroyHash`・`CryptReleaseContext`) の MD5。
//!
//! 規則は Windows 実機 (guest/cryptmd5.golden) で測った。ハンドルの値は Windows では確保したメモリの番地で、開いていない値を渡す
//! 使い方 (閉じた後の値も) は Windows の答えが決まらないので止める。

use std::collections::BTreeMap;

use md5::{Digest, Md5};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

/// 暗号のサービスの関数。
pub static APIS: [Api; 6] = [
    api!(Advapi32, "CryptAcquireContextW", crypt_acquire_context_w),
    api!(Advapi32, "CryptReleaseContext", crypt_release_context),
    api!(Advapi32, "CryptCreateHash", crypt_create_hash),
    api!(Advapi32, "CryptHashData", crypt_hash_data),
    api!(Advapi32, "CryptGetHashParam", crypt_get_hash_param),
    api!(Advapi32, "CryptDestroyHash", crypt_destroy_hash),
];

/// PROV_RSA_FULL。
const PROV_RSA_FULL: u32 = 1;
/// CRYPT_VERIFYCONTEXT (鍵の入れ物の無い提供者)。
const CRYPT_VERIFYCONTEXT: u32 = 0xF000_0000;
/// CALG_MD5。
const CALG_MD5: u32 = 0x8003;
/// HP_ALGID・HP_HASHVAL・HP_HASHSIZE。
const HP_ALGID: u32 = 1;
const HP_HASHVAL: u32 = 2;
const HP_HASHSIZE: u32 = 4;
/// MD5 の値。
type Md5Value = [u8; 16];
/// MD5 の値の長さ (HP_HASHSIZE の答え)。
const MD5_SIZE: u32 = 16;
const _: () = assert!(size_of::<Md5Value>() == 16);
/// 提供者とハッシュのハンドルの最初の値と間隔。
const FIRST_HANDLE: u32 = 0x00C0_0008;
const HANDLE_STEP: u32 = 8;

/// 取っている途中か、値を取り出したハッシュ。
#[derive(Clone, Debug)]
enum Hashing {
    /// データを足せる。
    Open(Md5),
    /// 値を取り出した (もうデータを足せない)。
    Done(Md5Value),
}

impl Hashing {
    /// ハッシュの値。取り出すとデータを足せなくなる。
    ///
    /// # 契約
    /// - 後: 足したデータの MD5。自分は `Done` になり、何度でも同じ値 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    /// - 変える: self
    fn value(&mut self) -> Md5Value {
        let value = match self {
            Hashing::Open(md5) => md5.finalize_reset().into(),
            Hashing::Done(value) => *value,
        };
        *self = Hashing::Done(value);
        value
    }
}

/// ハンドルの指すもの。
#[derive(Clone, Debug)]
enum Held {
    /// 提供者。
    Provider,
    /// 提供者 `provider` のハッシュ。
    Hash {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 取っているハッシュ。
        hashing: Hashing,
    },
}

/// 開いている提供者とハッシュ。
#[derive(Debug, Default)]
pub struct Crypt {
    /// 開いているもの (ハンドルの値で引く)。閉じた値は使い直さない。
    held: BTreeMap<u32, Held>,
    /// 今までに開いた数。
    opened: u32,
    /// CryptCreateHash が一度でも成功したか (最初の一度だけが最後のエラーを 0 にする)。
    hashed: bool,
}

impl Crypt {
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
            Some(Held::Provider) | None => Err(Bad::of(hash)),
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
    #[flux_rs::spec(fn(u32) -> Bad)]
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
#[flux_rs::spec(fn(u32, u32, u32) -> Room)]
const fn room_for(data: u32, room: u32, need: u32) -> Room {
    if data == 0 {
        Room::Ask
    } else if room >= need {
        Room::Write
    } else {
        Room::Short
    }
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32, u32) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Advapi32>, out: u32, handle: u32) -> Result<Reply, End> {
    match ctx.write_or_raise(Va::new(out), &handle.to_le_bytes())? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 名前の無い PROV_RSA_FULL と CRYPT_VERIFYCONTEXT でなければ `End` (鍵の入れ物は機械の状態を変える)
/// - 後: 新しい提供者のハンドルを書いて TRUE。最後のエラーは 0 @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn crypt_acquire_context_w(ctx: &mut Ctx<'_, '_, Advapi32>, (out, container, provider, kind, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if container != 0 || provider != 0 || kind != PROV_RSA_FULL || flags != CRYPT_VERIFYCONTEXT {
        return Err(unsupported("CryptAcquireContextW", Advapi32Case::OtherCryptProvider));
    }
    let handle = ctx.dll_mut().crypt.open(Held::Provider)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    hand_out(ctx, out, handle)
}

/// # 契約
/// - 拒む: 0 でない旗、[`Bad::answer`] の拒むハンドル、ハッシュを閉じていない提供者なら `End`
/// - 後: 提供者を閉じて TRUE (最後のエラーは変えない)。NULL は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。提供者は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn crypt_release_context(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CryptReleaseContext";
    if flags != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    let held = &ctx.dll().crypt.held;
    if !matches!(held.get(&provider), Some(Held::Provider)) {
        return Bad::of(provider).answer(ctx, API);
    }
    if held.values().any(|held| matches!(held, Held::Hash { provider: owner, .. } if *owner == provider)) {
        return Err(unsupported(API, Advapi32Case::ReleaseWithOpenHash));
    }
    ctx.dll_mut().crypt.held.remove(&provider);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者、CALG_MD5 でない種類、鍵、0 でない旗なら `End`
/// - 後: 空のハッシュのハンドルを書いて TRUE。最後のエラーはプロセスの最初の成功だけが 0 にし、他は変えない。NULL の提供者は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn crypt_create_hash(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, alg, key, flags, out): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CryptCreateHash";
    if alg != CALG_MD5 || key != 0 {
        return Err(unsupported(API, Advapi32Case::OtherHashAlgorithm));
    }
    if flags != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    if !matches!(ctx.dll().crypt.held.get(&provider), Some(Held::Provider)) {
        return Bad::of(provider).answer(ctx, API);
    }
    let crypt = &mut ctx.dll_mut().crypt;
    let handle = crypt.open(Held::Hash { provider, hashing: Hashing::Open(Md5::new()) })?;
    if !core::mem::replace(&mut crypt.hashed, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    hand_out(ctx, out, handle)
}

/// # 契約
/// - 拒む: 0 でない旗、[`Bad::answer`] の拒むハンドルなら `End`
/// - 後: データを足して TRUE (大きさ 0 は番地も状態も見ない。最後のエラーは変えない)。値を取り出した後の 0 でない大きさは NTE_BAD_HASH_STATE で FALSE。読めなければ access violation。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか読む途中で止まる。ハッシュは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn crypt_hash_data(ctx: &mut Ctx<'_, '_, Advapi32>, (hash, data, size, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CryptHashData";
    if flags != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    match ctx.dll_mut().crypt.hash(hash) {
        Err(bad) => return bad.answer(ctx, API),
        Ok(_) if size == 0 => return Ok(Reply::Return(TRUE)),
        Ok(Hashing::Done(_)) => return ctx.fail(WinError::BAD_HASH_STATE, FALSE),
        Ok(Hashing::Open(_)) => {}
    }
    let at = ctx.at();
    let mut bytes = vec![0u8; usize::try_from(size).map_err(|_| state("データの長さ"))?];
    if let Err(reply) = abi::read_into(ctx.process(), ctx.env(), Va::new(data), &mut bytes).or_raise(at)? {
        return Ok(reply);
    }
    if let Ok(Hashing::Open(md5)) = ctx.dll_mut().crypt.hash(hash) {
        md5.update(&bytes);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 0 でない旗、[`Bad::answer`] の拒むハンドル、HP_ALGID・HP_HASHVAL・HP_HASHSIZE でない項目なら `End`
/// - 後: 種類・値・長さの 16 を [`room_for`] の答えで渡し、`*size` を要る大きさにする。値を渡せたときだけ、もうデータを足せなくなる。最後のエラーは足りないときだけ ERROR_MORE_DATA で、他は変えない。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE。読み書きできなければ access violation @test(sake::guests cryptmd5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値か大きさか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn crypt_get_hash_param(ctx: &mut Ctx<'_, '_, Advapi32>, (hash, which, data, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CryptGetHashParam";
    if flags != 0 {
        return Err(unsupported(API, Advapi32Case::CryptFlags));
    }
    let need = match which {
        HP_ALGID | HP_HASHSIZE => 4,
        HP_HASHVAL => MD5_SIZE,
        _ => return Err(unsupported(API, Advapi32Case::OtherHashParam)),
    };
    if let Err(bad) = ctx.dll_mut().crypt.hash(hash) {
        return bad.answer(ctx, API);
    }
    let room = match ctx.read_or_raise::<[u8; 4]>(Va::new(size))? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let answer = room_for(data, room, need);
    if answer == Room::Write {
        let written = match (which, ctx.dll_mut().crypt.hash(hash)) {
            (HP_HASHVAL, Ok(hashing)) => {
                let value = hashing.value();
                ctx.write_or_raise(Va::new(data), &value)?
            }
            (HP_ALGID, _) => ctx.write_or_raise(Va::new(data), &CALG_MD5.to_le_bytes())?,
            (_, _) => ctx.write_or_raise(Va::new(data), &MD5_SIZE.to_le_bytes())?,
        };
        if let Err(reply) = written {
            return Ok(reply);
        }
    }
    if let Err(reply) = ctx.write_or_raise(Va::new(size), &need.to_le_bytes())? {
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn crypt_destroy_hash(ctx: &mut Ctx<'_, '_, Advapi32>, (hash,): (u32,)) -> Result<Reply, End> {
    if let Err(bad) = ctx.dll_mut().crypt.hash(hash) {
        return bad.answer(ctx, "CryptDestroyHash");
    }
    ctx.dll_mut().crypt.held.remove(&hash);
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
