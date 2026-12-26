//! 暗号のサービスの提供者を取る CryptAcquireContextA・CryptAcquireContextW と、乱数の CryptGenRandom。
//!
//! 答えの表は guest/crypta.golden・guest/cryptw.golden (Windows 実機)。

use super::{Advapi32, Bad, Held, hand_out};
use sake::win::ctx::Capacity;
use sake::win::args::{Flags, Hcrypt, ProviderType};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{FALSE, TRUE, unsupported};
use crate::cases::Advapi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sha1::{Digest, Sha1};

/// PROV_RSA_FULL。
const PROV_RSA_FULL: u32 = 1;
/// PROV_INTEL_SEC (一つの版だけの提供者の種類)。
const PROV_INTEL_SEC: u32 = 22;
/// 提供者の種類の番号の範囲 (1 から MAXPROVTYPE の 999) の次。
const PROVIDER_TYPE_END: u32 = 1000;
/// CRYPT_VERIFYCONTEXT (鍵の入れ物の無い提供者)。
const CRYPT_VERIFYCONTEXT: u32 = 0xF000_0000;
/// 意味の無い旗のビットを CRYPT_VERIFYCONTEXT に足した、測った旗。
const VERIFY_WITH_UNKNOWN: u32 = 0xF000_0001;
/// 提供者の名前の長さの上限 (MAX_PATH)。
const NAME_LIMIT: usize = 260;

/// 提供者の名前の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Name {
    /// NULL (種類の既定の提供者)。
    Default,
    /// `Intel Hardware Cryptographic Service Provider` (機械に無い)。
    Intel,
    /// 機械に無い、測った他の名前。
    Absent,
}

impl Name {
    /// 名前 `name` の種類。
    ///
    /// # 契約
    /// - 拒む: 測っていない名前なら `None` (機械に登録があるかを測っていない)
    /// - 後: 測った名前の種類 @test(sake::guests cryptw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの中身でも (比べるだけ)
    const fn of(name: &[u8]) -> Option<Name> {
        match name {
            b"Intel Hardware Cryptographic Service Provider" => Some(Name::Intel),
            b"No Such Provider" => Some(Name::Absent),
            _ => None,
        }
    }
}

/// 提供者を取る求めへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// 開く。
    Open,
    /// この最後のエラーで FALSE (受け取り先は変えない)。
    Refuse(WinError),
    /// 知らない旗: 受け取り先に 0 を書いて NTE_BAD_FLAGS で FALSE。
    BadFlags,
}

/// 名前 `name`・種類 `kind`・旗 `flags` の、鍵の入れ物の名前の無い求めへの答え。
///
/// # 契約
/// - 拒む: 測っていない組なら `None` (旗 0 の既定の提供者は、鍵の入れ物が機械の状態を変える)
/// - 後: 名前の無い PROV_RSA_FULL と CRYPT_VERIFYCONTEXT は開く。種類 0 と 999 より上は NTE_BAD_PROV_TYPE、名前の無い PROV_INTEL_SEC は NTE_PROV_TYPE_NOT_DEF、無い名前は NTE_KEYSET_NOT_DEF、旗 0xF0000001 は `BadFlags` @kani(advapi_crypt_verdicts) @test(sake::guests cryptw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と旗はどの値でも (比べるだけ)
pub(super) const fn verdict(name: Name, kind: u32, flags: u32) -> Option<Verdict> {
    match (name, kind, flags) {
        (Name::Default, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) => Some(Verdict::Open),
        (Name::Default, PROV_RSA_FULL, VERIFY_WITH_UNKNOWN) => Some(Verdict::BadFlags),
        (Name::Default, PROV_INTEL_SEC, 0 | CRYPT_VERIFYCONTEXT) => Some(Verdict::Refuse(WinError::PROV_TYPE_NOT_DEF)),
        (Name::Default, 0 | PROVIDER_TYPE_END.., CRYPT_VERIFYCONTEXT) => Some(Verdict::Refuse(WinError::BAD_PROV_TYPE)),
        (Name::Intel, PROV_INTEL_SEC, 0 | CRYPT_VERIFYCONTEXT) | (Name::Absent, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) => {
            Some(Verdict::Refuse(WinError::KEYSET_NOT_DEF))
        }
        _ => None,
    }
}

/// `api` の、名前 `name` の提供者を取る。
///
/// # 契約
/// - 拒む: 名前のある鍵の入れ物と [`verdict`] に無い組なら `End`
/// - 後: [`verdict`] の答え。開けば新しいハンドルを書いて TRUE で最後のエラーは 0 @test(sake::guests cryptw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Option<Name>, (Va, Va, ProviderType, Flags)) -> Result<Reply, End>)]
fn acquire(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, name: Option<Name>, (out, container, kind, flags): (Va, Va, ProviderType, Flags)) -> Result<Reply, End> {
    let verdict = name.filter(|_| container.get() == 0).and_then(|name| verdict(name, kind.0, flags.0));
    match verdict.ok_or_else(|| unsupported(api, Advapi32Case::OtherCryptProvider))? {
        Verdict::Open => {
            let handle = ctx.dll_mut().crypt.open(Held::Provider)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            hand_out(ctx, out, handle)
        }
        Verdict::Refuse(error) => ctx.fail(error, FALSE),
        Verdict::BadFlags => match ctx.write_or_raise(out, &0u32.to_le_bytes())? {
            Ok(()) => ctx.fail(WinError::BAD_FLAGS, FALSE),
            Err(reply) => Ok(reply),
        },
    }
}

/// # 契約
/// - 拒む: 名前のある提供者 (W の版だけで測った) と、[`acquire`] の拒む組なら `End`
/// - 後: [`acquire`] の答え @test(sake::guests crypta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va, ProviderType, Flags)) -> Result<Reply, End>)]
pub(super) fn crypt_acquire_context_a(ctx: &mut Ctx<'_, '_, Advapi32>, (out, container, provider, kind, flags): (Va, Va, Va, ProviderType, Flags)) -> Result<Reply, End> {
    let name = (provider.get() == 0).then_some(Name::Default);
    acquire(ctx, "CryptAcquireContextA", name, (out, container, kind, flags))
}

/// # 契約
/// - 拒む: 読めない名前、[`Name::of`] の拒む名前と、[`acquire`] の拒む組なら `End`
/// - 後: [`acquire`] の答え @test(sake::guests cryptw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーかハンドルを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va, ProviderType, Flags)) -> Result<Reply, End>)]
pub(super) fn crypt_acquire_context_w(ctx: &mut Ctx<'_, '_, Advapi32>, (out, container, provider, kind, flags): (Va, Va, Va, ProviderType, Flags)) -> Result<Reply, End> {
    const API: &str = "CryptAcquireContextW";
    let name = if provider.get() == 0 {
        Some(Name::Default)
    } else {
        abi::read_wide(ctx.process(), ctx.env(), provider, NAME_LIMIT)
            .or_unsupported(API, Advapi32Case::UnreadableArgs)?
            .and_then(|name| name.ascii())
            .and_then(|name| Name::of(&name))
    };
    acquire(ctx, API, name, (out, container, kind, flags))
}

/// 乱数の塊 (SHA-1 の値)。
type Block = [u8; 20];

/// 乱数の `serial` 番目の塊。
///
/// # 契約
/// - 後: 番号の SHA-1 (番号ごとに違い、同じ番号ならいつも同じ) @test(random_blocks_differ)
///
/// 篩型で絞らない: 番号はどの値でも (ハッシュを取るだけ)
fn block(serial: u64) -> Block {
    Sha1::digest(serial.to_le_bytes()).into()
}

/// `first` 番目の塊から並べた `length` バイトの乱数と、使った塊の数。
///
/// # 契約
/// - 後: [`block`] の並びの初めの `length` バイトと、使った塊の数 @test(random_blocks_differ)
///
/// 篩型で絞らない: 長さと番号はどの値でも (並べるだけ)
pub(crate) fn random_bytes(length: usize, first: u64) -> (Vec<u8>, u64) {
    let mut bytes = vec![0u8; length];
    let mut taken = 0u64;
    for chunk in bytes.chunks_mut(size_of::<Block>()) {
        chunk.iter_mut().zip(block(first.wrapping_add(taken))).for_each(|(byte, random)| *byte = random);
        taken = taken.wrapping_add(1);
    }
    (bytes, taken)
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者と、書けない受け取り先なら `End`
/// - 後: `length` バイトの乱数 ([`block`] の並び) を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない)。NULL の提供者は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。乱数の番号は書けた後で進める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Capacity, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_gen_random(ctx: &mut Ctx<'_, '_, Advapi32>, (provider, length, buffer): (Hcrypt, Capacity, Va)) -> Result<Reply, End> {
    const API: &str = "CryptGenRandom";
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, API);
    }
    fill(ctx, API, length, buffer)
}

/// RtlGenRandom (advapi32 の名前は SystemFunction036)。提供者の無い [`crypt_gen_random`] (7z.exe の暗号化)。
///
/// # 契約
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: `length` バイトの乱数を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない) @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Capacity)) -> Result<Reply, End>)]
pub(super) fn gen_random(ctx: &mut Ctx<'_, '_, Advapi32>, (buffer, length): (Va, Capacity)) -> Result<Reply, End> {
    fill(ctx, "SystemFunction036", length, buffer)
}

/// 乱数の並びの次を `buffer` へ `length` バイト書いて TRUE。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Capacity, Va) -> Result<Reply, End>)]
fn fill(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, length: Capacity, buffer: Va) -> Result<Reply, End> {
    let serial = ctx.dll().crypt.randoms;
    let (bytes, taken) = random_bytes(sake::guest::host_len(length.0), serial);
    if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Advapi32Case::UnwritableRandom));
    }
    ctx.dll_mut().crypt.randoms = serial.wrapping_add(taken);
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    use super::block;

    #[test]
    fn random_blocks_differ() {
        let blocks: sake_ordered::BTreeSet<super::Block> = (0..1000).map(block).collect();
        assert_eq!(blocks.len(), 1000);
        assert_eq!(block(7), block(7));
    }
}
