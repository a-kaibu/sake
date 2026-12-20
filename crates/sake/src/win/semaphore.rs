//! セマフォ (kernel32 の `CreateSemaphoreA`・`ReleaseSemaphore` と、セマフォの `WaitForSingleObject`)。
//!
//! 残りの数を kome の合図 (待ちが成立するたびに 1 減る、上限は最大の数) の数にする。SDL 1.2 の
//! waveOut の音は、出し終えた区画ごとに ReleaseSemaphore し、音のスレッドがそれを待つ
//! (guest/semaphore.golden)。

use kome::{SignalMode, SignalOp, SignalSpec};

use super::api::{Api, At, FALSE, TRUE, api, pseudo, unsupported};
use sake_cpu::integer::saturating_u32_from_u64;

use super::error::WinError;
use super::handles::{Handle, Object};
use super::{Env, Reply, Windows, access_violation};
use crate::end::End;
use crate::guest::Va;

/// セマフォの関数。
pub static APIS: [Api; 2] = [
    api!("kernel32", "CreateSemaphoreA", create_semaphore_a, 4),
    api!("kernel32", "ReleaseSemaphore", release_semaphore, 3),
];

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性か名前の指定なら `End`。ハンドルが尽きれば `Limit`
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までなら、その数のセマフォのハンドルを返す (最後のエラーは 0)。他は ERROR_INVALID_PARAMETER で NULL。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 合図を作った後でハンドルが尽きれば合図を放してから止まる
fn create_semaphore_a(win: &mut Windows, env: &mut Env<'_>, at: At, [security, initial, maximum, name]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CreateSemaphoreA";
    // 実機はセキュリティ属性を受け付けて作る (membad プローブの secattr.valid)。属性は無視する。
    let _ = security;
    if name != 0 {
        return Err(unsupported(API, "名前つきのセマフォ"));
    }
    let (initial, maximum) = (initial.cast_signed(), maximum.cast_signed());
    if maximum <= 0 || initial < 0 || initial > maximum {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let spec = SignalSpec::new(SignalMode::Consume, u64::from(maximum.cast_unsigned())).starting_at(u64::from(initial.cast_unsigned()));
    super::api::signal_handle(win, env, at, spec, Object::Semaphore)
}

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: 数を `count` 増やし、前の数を書いて (NULL なら書かず) TRUE。正でない `count` は ERROR_INVALID_PARAMETER、最大の数を超えるなら数を変えずに ERROR_TOO_MANY_POSTS、セマフォでなければ ERROR_INVALID_HANDLE で FALSE。前の数を書けなければ access violation (数は増えたまま)
/// - 変える: env
/// - 失敗: 変えうる env — 数を増やした後で前の数を書く途中で止まる
/// - 順序: 数を増やしてから前の数を書く
fn release_semaphore(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, count, previous]: [u32; 3]) -> Result<Reply, End> {
    // 実機は疑似ハンドルを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブの relmutex.pseudo)。
    let Some(Object::Semaphore(object)) = win.handles.get(Handle(handle)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    };
    if count.cast_signed() <= 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE);
    }
    let before = match env.kernel.signal(win.process, object, SignalOp::Add(u64::from(count))) {
        Ok(before) => before,
        Err(kome::Error::Refused(kome::Refusal::SignalOverflow)) => return win.fail(env, at.thread, WinError::TOO_MANY_POSTS, FALSE),
        Err(error) => return Err(End::from(error)),
    };
    if previous != 0 {
        let before = saturating_u32_from_u64(before);
        if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(previous), before))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(TRUE))
}
