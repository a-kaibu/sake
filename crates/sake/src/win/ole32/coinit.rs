//! COM の初期化 (ole32 の `CoInitialize`・`CoUninitialize`) と GUID の生成 (`CoCreateGuid`)。
//!
//! 全て Windows 実機 (guest/coinit.golden) で測った。スレッドごとに初期化の回数を数える。
//! - CoInitialize(NULL): 初めて (回数 0) なら S_OK で最後のエラーを 0 にする。二度目からは S_FALSE で最後のエラーを変えない。
//! - 予約の引数が NULL でなければ E_INVALIDARG で最後のエラーを 0 にする (初期化した後で測った)。
//! - CoUninitialize: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (CoCreateInstance がサーバを
//!   載せていれば 0) にする。他の回と、初期化していない
//!   スレッドの呼び出しは最後のエラーを変えない。
//! - OleInitialize(NULL) と OleUninitialize (guest/oleinit.golden): COM の初期化の回数を CoInitialize と同じく足し引きし
//!   (答えと最後のエラーも同じ: 初めては S_OK と 0、二度目からは S_FALSE で変えない、最後の一回の解放は ERROR_MOD_NOT_FOUND)、
//!   OLE の初期化の回数を別に数える。OLE の初期化の後の CoInitialize は S_FALSE。OLE の回数が 0 で COM も初期化していない
//!   スレッドの OleUninitialize は何もしない。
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
use crate::win::ole32::{Ole32, needs};
use crate::end::End;
use crate::guest::Va;

/// COM の初期化の関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "CoInitialize", co_initialize),
    api!(Ole32, "CoUninitialize", co_uninitialize),
    api!(Ole32, "OleInitialize", ole_initialize),
    api!(Ole32, "OleUninitialize", ole_uninitialize),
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
    /// スレッドごとの OLE の初期化の回数。
    ole: BTreeMap<ThreadId, u32>,
    /// 作った GUID の数。
    guids: u64,
    /// CoCreateInstance を呼んだことがあるか。
    activated: bool,
    /// CoCreateInstance がクラスのサーバを載せたことがあるか。
    served: bool,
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

    /// 次の版 4 の GUID (CoCreateGuid と、rpcrt4 の UuidCreate)。
    ///
    /// # 契約
    /// - 後: 通し番号の [`guid`] を返し、番号を一つ進める @test(sake::guests krkrmisc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (回る)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub(in crate::win) fn next_guid(&mut self) -> [u8; 16] {
        let bytes = guid(self.guids);
        self.guids = self.guids.wrapping_add(1);
        bytes
    }

    /// CoCreateInstance を呼んだと覚え、プロセスで最初の呼び出しだったかを返す。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しだけ真 @test(sake::guests comdsound::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) const fn first_activation(&mut self) -> bool {
        !core::mem::replace(&mut self.activated, true)
    }

    /// CoCreateInstance がクラスのサーバの DLL を載せたと覚える。
    ///
    /// # 契約
    /// - 後: 最後の CoUninitialize がサーバを降ろし、最後のエラーを 0 にする @test(sake::guests comdsound::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) const fn loaded_server(&mut self) {
        self.served = true;
    }

    /// スレッドの最後の CoUninitialize の後の最後のエラー。
    ///
    /// # 契約
    /// - 後: サーバを載せていれば 0 (guest/comdsound.golden の uninit)、いなければ ERROR_MOD_NOT_FOUND (guest/coinit.golden) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests coinit::the_default_host_matches_windows)
    const fn uninitialized_error(&self) -> WinError {
        if self.served { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND }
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
/// - 後: 番号を混ぜた 128 ビットの、Data3 の上位 4 ビットを版 4、Data4[0] の上位 2 ビットを変種 0b10 にしたもの (番号ごとに違う) @kani(ole_guid_version) @test(guids_are_version_4_and_differ)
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
/// - 失敗: 変えうる ctx — 番号を進めた後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn co_create_guid(ctx: &mut Ctx<'_, '_, Ole32>, (out,): (u32,)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = ctx.dll_mut().co_init.next_guid();
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_fault()?.is_err() {
        return Err(unsupported("CoCreateGuid", Ole32Case::UnwritableOut));
    }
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
    initialize(ctx, API).map(Reply::Return)
}

/// COM の初期化の回数を一つ足す (CoInitialize(NULL) と OleInitialize(NULL))。
///
/// # 契約
/// - 拒む: 回数が尽きれば `api` の `Unsupported`
/// - 後: 初めてなら S_OK と最後のエラー 0、二度目からは S_FALSE (最後のエラーは変えない) @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を足した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 答えは HRESULT の S_OK か S_FALSE (ゲストへ返す語)
#[flux_rs::sig(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
fn initialize(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str) -> Result<u32, End> {
    let thread = ctx.thread();
    let count = ctx.dll().co_init.counts.get(&thread).copied().unwrap_or(0);
    let (next, answer) = init_step(count).ok_or(unsupported(api, Ole32Case::InitCountExhausted))?;
    ctx.dll_mut().co_init.counts.insert(thread, next);
    needs::touch_error_info(ctx);
    if answer == S_OK {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(answer)
}

/// 回数 `count` のスレッドの COM の初期化の次の回数と答え。
///
/// # 契約
/// - 拒む: 回数が尽きていれば None
/// - 後: 回数を一つ足し、初めて (0) なら S_OK、他は S_FALSE @kani(init_step_rule)
///
/// 篩型で絞らない: 回数は u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<(u32, u32)>)]
const fn init_step(count: u32) -> Option<(u32, u32)> {
    match count.checked_add(1) {
        Some(next) => Some((next, if count == 0 { S_OK } else { S_FALSE })),
        None => None,
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らす。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND (サーバを載せていれば 0) にする。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
fn co_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, (): ()) -> Result<Reply, End> {
    uninitialize(ctx)
}

/// COM の初期化の回数を一つ減らす (CoUninitialize と OleUninitialize)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らして 0 を返す。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND ([`Com::uninitialized_error`]) か 0 にし、エラーの情報を手放す。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests oleinit::the_default_host_matches_windows) @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<Reply, End>)]
fn uninitialize(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().co_init.counts.get(&thread).copied() {
        None | Some(0) => Ok(Reply::Return(0)),
        Some(1) => {
            ctx.dll_mut().co_init.counts.remove(&thread);
            if needs::automation_loaded(ctx) {
                ctx.dll_mut().co_init.loaded_server();
            }
            let error = ctx.dll().co_init.uninitialized_error();
            ctx.set_last_error(error)?;
            needs::abandon_error_info(ctx)
        }
        Some(count) => {
            ctx.dll_mut().co_init.counts.insert(thread, count.saturating_sub(1));
            Ok(Reply::Return(0))
        }
    }
}

/// OleUninitialize がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OleRelease {
    /// OLE の回数を一つ減らし、COM の回数も一つ減らす。
    Release,
    /// OLE も COM も初期化していない: 何もしない。
    Nothing,
}

/// OLE の回数 `ole` と COM の回数 `co` のスレッドの OleUninitialize。
///
/// # 契約
/// - 拒む: OLE の回数が 0 で COM を初期化しているスレッドは `OleUninitializeWithoutOle` (測っていない)
/// - 後: OLE の回数があれば `Release`、どちらも 0 なら `Nothing` @kani(ole_release_rule)
///
/// 篩型で絞らない: 回数は u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32) -> Result<OleRelease, Ole32Case>)]
const fn ole_release(ole: u32, co: u32) -> Result<OleRelease, Ole32Case> {
    match (ole, co) {
        (0, 0) => Ok(OleRelease::Nothing),
        (0, _) => Err(Ole32Case::OleUninitializeWithoutOle),
        _ => Ok(OleRelease::Release),
    }
}

/// # 契約
/// - 拒む: NULL でない予約の引数 (測っていない)、回数が尽きれば `Unsupported`
/// - 後: COM の初期化の回数を CoInitialize(NULL) と同じく足して同じ答え (初めては S_OK と最後のエラー 0、他は S_FALSE)、OLE の回数を一つ足す @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — COM の回数を足した後で止まる
///
/// 篩型で絞らない: 予約の引数はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn ole_initialize(ctx: &mut Ctx<'_, '_, Ole32>, (reserved,): (u32,)) -> Result<Reply, End> {
    const API: &str = "OleInitialize";
    if reserved != 0 {
        return Err(unsupported(API, Ole32Case::OleReservedArg));
    }
    let thread = ctx.thread();
    let ole = ctx.dll().co_init.ole.get(&thread).copied().unwrap_or(0);
    let next = ole.checked_add(1).ok_or(unsupported(API, Ole32Case::InitCountExhausted))?;
    let answer = initialize(ctx, API)?;
    ctx.dll_mut().co_init.ole.insert(thread, next);
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: OLE を初期化していないで COM を初期化しているスレッド (測っていない) は `Unsupported`
/// - 後: OLE の回数を一つ減らし、COM の回数を CoUninitialize と同じく減らす (最後の一回は ERROR_MOD_NOT_FOUND)。どちらも初期化していないスレッドは何もしない @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — OLE の回数を減らした後で止まる
fn ole_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let ole = ctx.dll().co_init.ole.get(&thread).copied().unwrap_or(0);
    let co = ctx.dll().co_init.counts.get(&thread).copied().unwrap_or(0);
    match ole_release(ole, co).map_err(|case| unsupported("OleUninitialize", case))? {
        OleRelease::Nothing => Ok(Reply::Return(0)),
        OleRelease::Release => {
            ctx.dll_mut().co_init.ole.insert(thread, ole.saturating_sub(1));
            uninitialize(ctx)
        }
    }
}

#[cfg(kani)]
mod proofs;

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
