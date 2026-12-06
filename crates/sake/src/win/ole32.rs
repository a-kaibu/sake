//! COM の初期化 (ole32 の `CoInitialize`・`CoUninitialize`)。
//!
//! 全て Windows 実機 (guest/coinit.golden) で測った。スレッドごとに初期化の回数を数える。
//! - CoInitialize(NULL): 初めて (回数 0) なら S_OK で最後のエラーを 0 にする。二度目からは S_FALSE で最後のエラーを変えない。
//! - 予約の引数が NULL でなければ E_INVALIDARG で最後のエラーを 0 にする (初期化した後で測った)。
//! - CoUninitialize: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND にする。他の回と、初期化していない
//!   スレッドの呼び出しは最後のエラーを変えない。

use std::collections::BTreeMap;

use kome::ThreadId;

use super::api::{Api, At, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;

/// COM の初期化の関数。
pub static APIS: [Api; 2] = [
    api!("ole32", "CoInitialize", co_initialize, 1),
    api!("ole32", "CoUninitialize", co_uninitialize, 0),
];

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE (既に初期化してある)。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// スレッドごとの COM の初期化の回数。
#[derive(Debug, Default)]
pub struct Com {
    counts: BTreeMap<ThreadId, u32>,
}

/// # 契約
/// - 前: なし
/// - 拒む: 初期化していないスレッドへの NULL でない予約の引数 (測っていない)、回数が尽きれば `End`
/// - 後: 予約の引数が NULL でなければ E_INVALIDARG と最後のエラー 0。NULL なら回数を一つ足し、初めてなら S_OK と最後のエラー 0、二度目からは S_FALSE (最後のエラーは変えない) @test(sake::coinit coinit::the_default_host_matches_windows)
/// - 変える: env, win.co_init
/// - 失敗: 変えうる env, win.co_init — 回数を足した後で最後のエラーを書く途中で止まる
fn co_initialize(win: &mut Windows, env: &mut Env<'_>, at: At, [reserved]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CoInitialize";
    let count = win.co_init.counts.get(&at.thread).copied().unwrap_or(0);
    if reserved != 0 {
        if count == 0 {
            return Err(unsupported(API, "初期化していないスレッドへの NULL でない予約の引数"));
        }
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let next = count.checked_add(1).ok_or(unsupported(API, "尽きた初期化の回数"))?;
    win.co_init.counts.insert(at.thread, next);
    if count != 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らす。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND にする。初期化していないスレッドは何もしない @test(sake::coinit coinit::the_default_host_matches_windows)
/// - 変える: env, win.co_init
/// - 失敗: 変えうる env, win.co_init — 回数を減らした後で最後のエラーを書く途中で止まる
fn co_uninitialize(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    match win.co_init.counts.get(&at.thread).copied() {
        None | Some(0) => {}
        Some(1) => {
            win.co_init.counts.remove(&at.thread);
            win.set_last_error(env, at.thread, WinError::MOD_NOT_FOUND)?;
        }
        Some(count) => {
            win.co_init.counts.insert(at.thread, count.saturating_sub(1));
        }
    }
    Ok(Reply::Return(0))
}
