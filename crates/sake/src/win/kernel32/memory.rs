//! 仮想メモリ (kernel32 の VirtualAlloc・VirtualFree・VirtualQuery・VirtualProtect)。


use crate::win::error::WinError;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, FALSE, TRUE, api};
use crate::win::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!("kernel32", "VirtualAlloc", virtual_alloc),
    api!("kernel32", "VirtualFree", virtual_free),
    api!("kernel32", "VirtualQuery", virtual_query),
    api!("kernel32", "VirtualProtect", virtual_protect),
];

/// # 契約
/// - 前: なし
/// - 拒む: 確保の途中の失敗
/// - 後: 確保か予約した場所。できなければ最後のエラーを付けて 0
/// - 変える: env, win.kernel32
/// - 失敗: 変えうる env, win.kernel32 — 確保の途中か、最後のエラーを書く途中で止まる
fn virtual_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind, protect]: [u32; 4]) -> Result<Reply, End> {
    match win.virtual_alloc(env, addr, size, kind, protect)? {
        Ok(base) => Ok(Reply::Return(base)),
        Err(error) => win.fail(env, at.thread, error, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 解放の途中の失敗
/// - 後: 解放して TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: env, win.kernel32
/// - 失敗: 変えうる env, win.kernel32 — 解放の途中か、最後のエラーを書く途中で止まる
fn virtual_free(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind]: [u32; 3]) -> Result<Reply, End> {
    match win.virtual_free(env, addr, size, kind)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => win.fail(env, at.thread, error, FALSE),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: Windows と形の違う確保やイメージの書き込めるページを問う
/// - 後: 長さが構造体より短ければ BAD_LENGTH、利用者の範囲の外なら INVALID_PARAMETER、NULL でない書けない受け取り先なら NOACCESS を付けて 0。そうでなければ答えを (NULL なら書かずに) 28 (最後のエラーは変えない) @test(sake::vquery vquery::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn virtual_query(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, info, length]: [u32; 3]) -> Result<Reply, End> {
    if length < crate::win::kernel32::vm::BasicInfo::LEN {
        return win.fail(env, at.thread, WinError::BAD_LENGTH, 0);
    }
    let answer = match win.virtual_query(env, addr)? {
        Ok(answer) => answer,
        Err(error) => return win.fail(env, at.thread, error, 0),
    };
    // NULL の受け取り先は、何も書かずに成功する (guest/vquery.golden の buffer.null)。
    if info != 0 && abi::write_bytes(win.core.process, env, Va::new(info), &answer.bytes()).or_fault()?.is_err() {
        return win.fail(env, at.thread, WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(crate::win::kernel32::vm::BasicInfo::LEN))
}

/// # 契約
/// - 前: なし
/// - 拒む: 権限を変える途中やメモリの操作の失敗なら `End`
/// - 後: 権限を変えて受け取り先に前の権限を書き TRUE。できなければ最後のエラーを付けて FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 権限を変える途中で止まる @test(sake::vquery vquery::the_default_host_matches_windows)
fn virtual_protect(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, protect, old]: [u32; 4]) -> Result<Reply, End> {
    match win.virtual_protect(env, addr, size, protect)? {
        Ok(before) => {
            match abi::write_bytes(win.core.process, env, Va::new(old), &before.to_le_bytes()).or_raise(at)? {
                Ok(()) => Ok(Reply::Return(TRUE)),
                Err(reply) => Ok(reply),
            }
        }
        Err(error) => {
            // 実機は失敗でも受け取り先へ書く: 無効な指定は 0、確定していないページは PAGE_NOACCESS。
            let reported: u32 = match error { WinError::INVALID_PARAMETER => 0, WinError::INVALID_ADDRESS => 1, _ => 0 };
            match abi::write_bytes(win.core.process, env, Va::new(old), &reported.to_le_bytes()).or_raise(at)? {
                Ok(()) => win.fail(env, at.thread, error, FALSE),
                Err(reply) => Ok(reply),
            }
        }
    }
}
