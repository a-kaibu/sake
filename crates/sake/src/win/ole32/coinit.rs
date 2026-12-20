//! COM の初期化 (ole32 の `CoInitialize`・`CoUninitialize`) と GUID の生成 (`CoCreateGuid`)。
//!
//! 全て Windows 実機 (guest/coinit.golden) で測った。スレッドごとに初期化の回数を数える。
//! - CoInitialize(NULL): 初めて (回数 0) なら S_OK で最後のエラーを 0 にする。二度目からは S_FALSE で最後のエラーを変えない。
//! - 予約の引数が NULL でなければ E_INVALIDARG で最後のエラーを 0 にする (初期化した後で測った)。
//! - CoUninitialize: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND にする。他の回と、初期化していない
//!   スレッドの呼び出しは最後のエラーを変えない。
//! - CoCreateGuid (guest/krkrmisc.golden): 版 4 (乱数) と RFC 4122 の変種の GUID を書いて S_OK、呼ぶごとに違う値。
//!   NULL は E_INVALIDARG。どちらも最後のエラーは変えない。sake は記録と再生で同じ実行になるように、プロセスの中の
//!   通し番号を SplitMix64 で混ぜた値を使う (実機の GUID は実行ごとに違うが、ゲストは値の中身に頼れない)。

use crate::win::cases::Ole32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use kome::ThreadId;

use crate::win::api::{Api, api, unsupported};
use crate::win::ole32::com::S_OK;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::end::End;
use crate::guest::Va;

/// COM の初期化の関数。
pub static APIS: [Api; 3] = [
    api!(Ole32, "CoInitialize", co_initialize),
    api!(Ole32, "CoUninitialize", co_uninitialize),
    api!(Ole32, "CoCreateGuid", co_create_guid),
];

/// S_FALSE (既に初期化してある)。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// スレッドごとの COM の初期化の回数。
#[derive(Debug, Default)]
pub struct Com {
    counts: BTreeMap<ThreadId, u32>,
    /// 作った GUID の数。
    guids: u64,
}

impl Com {
    /// スレッド `thread` が COM を初期化しているか。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn initialized(&self, thread: ThreadId) -> bool {
        self.counts.get(&thread).is_some_and(|count| *count != 0)
    }
}

/// SplitMix64 の一段。
///
/// # 契約
/// - 後: `state` を黄金比の定数だけ進めた値を混ぜた 64 ビット (異なる `state` は異なる値) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u64) -> u64)]
const fn mix(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 通し番号 `serial` の GUID の 16 バイト。
///
/// # 契約
/// - 後: 番号を混ぜた 128 ビットの、Data3 の上位 4 ビットを版 4、Data4[0] の上位 2 ビットを変種 0b10 にしたもの (番号ごとに違う) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u64) -> [u8; 16])]
fn guid(serial: u64) -> [u8; 16] {
    let low = mix(serial.wrapping_mul(2));
    let high = mix(serial.wrapping_mul(2).wrapping_add(1));
    let mut bytes = [0u8; 16];
    let (first, second) = bytes.split_at_mut(8);
    first.copy_from_slice(&low.to_le_bytes());
    second.copy_from_slice(&high.to_le_bytes());
    if let Some(version) = bytes.get_mut(7) {
        *version = (*version & 0x0F) | 0x40;
    }
    if let Some(variant) = bytes.get_mut(8) {
        *variant = (*variant & 0x3F) | 0x80;
    }
    bytes
}

/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: NULL は E_INVALIDARG。他は次の通し番号の GUID を書いて S_OK。どちらも最後のエラーは変えない @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。番号は書けた後で進める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn co_create_guid(ctx: &mut Ctx<'_, '_, Ole32>, (out,): (u32,)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = guid(ctx.dll().co_init.guids);
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_fault()?.is_err() {
        return Err(unsupported("CoCreateGuid", Ole32Case::UnwritableOut));
    }
    ctx.dll_mut().co_init.guids = ctx.dll_mut().co_init.guids.wrapping_add(1);
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 初期化していないスレッドへの NULL でない予約の引数 (測っていない)、回数が尽きれば `End`
/// - 後: 予約の引数が NULL でなければ E_INVALIDARG と最後のエラー 0。NULL なら回数を一つ足し、初めてなら S_OK と最後のエラー 0、二度目からは S_FALSE (最後のエラーは変えない) @test(sake::guests coinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を足した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn co_initialize(ctx: &mut Ctx<'_, '_, Ole32>, (reserved,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    const API: &str = "CoInitialize";
    let count = ctx.dll().co_init.counts.get(&thread).copied().unwrap_or(0);
    if reserved != 0 {
        if count == 0 {
            return Err(unsupported(API, Ole32Case::ReservedOnUninitializedThread));
        }
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let next = count.checked_add(1).ok_or(unsupported(API, Ole32Case::InitCountExhausted))?;
    ctx.dll_mut().co_init.counts.insert(thread, next);
    if count != 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らす。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND にする。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
fn co_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().co_init.counts.get(&thread).copied() {
        None | Some(0) => {}
        Some(1) => {
            ctx.dll_mut().co_init.counts.remove(&thread);
            ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
        }
        Some(count) => {
            ctx.dll_mut().co_init.counts.insert(thread, count.saturating_sub(1));
        }
    }
    Ok(Reply::Return(0))
}

#[cfg(test)]
mod tests {
    use super::guid;

    #[test]
    fn guids_are_version_4_and_differ() {
        let mut seen = std::collections::BTreeSet::new();
        for serial in 0..1000 {
            let bytes = guid(serial);
            assert_eq!(bytes[7] >> 4, 4);
            assert_eq!(bytes[8] >> 6, 2);
            assert!(seen.insert(bytes));
        }
    }
}
