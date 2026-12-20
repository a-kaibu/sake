//! セマフォ (kernel32 の `CreateSemaphoreA`・`ReleaseSemaphore` と、セマフォの `WaitForSingleObject`)。
//!
//! 残りの数を kome の合図 (待ちが成立するたびに 1 減る、上限は最大の数) の数にする。SDL 1.2 の
//! waveOut の音は、出し終えた区画ごとに ReleaseSemaphore し、音のスレッドがそれを待つ
//! (guest/semaphore.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use kome::{SignalMode, SignalOp, SignalSpec};

use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::{Reply, access_violation};
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// セマフォの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreateSemaphoreA", create_semaphore_a),
    api!(Kernel32, "ReleaseSemaphore", release_semaphore),
];

/// # 契約
/// - 拒む: セキュリティ属性か名前の指定なら `End`。ハンドルが尽きれば `Limit`
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までなら、その数のセマフォのハンドルを返す (最後のエラーは 0)。他は ERROR_INVALID_PARAMETER で NULL。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後でハンドルが尽きれば合図を放してから止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, initial, maximum, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateSemaphoreA";
    if security != 0 {
        return Err(unsupported(API, Kernel32Case::SecurityAttributesGiven));
    }
    if name != 0 {
        return Err(unsupported(API, Kernel32Case::NamedSemaphore));
    }
    let (initial, maximum) = (initial.cast_signed(), maximum.cast_signed());
    if maximum <= 0 || initial < 0 || initial > maximum {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let spec = SignalSpec::new(SignalMode::Consume, u64::from(maximum.cast_unsigned())).starting_at(u64::from(initial.cast_unsigned()));
    crate::win::kernel32::event::signal_handle(ctx, spec, Object::Semaphore)
}

/// # 契約
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: 数を `count` 増やし、前の数を書いて (NULL なら書かず) TRUE。正でない `count` は ERROR_INVALID_PARAMETER、最大の数を超えるなら数を変えずに ERROR_TOO_MANY_POSTS、セマフォでなければ ERROR_INVALID_HANDLE で FALSE。前の数を書けなければ access violation (数は増えたまま)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を増やした後で前の数を書く途中で止まる
/// - 順序: 数を増やしてから前の数を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn release_semaphore(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, count, previous): (u32, u32, u32)) -> Result<Reply, End> {
    let process = ctx.process();
    let at = ctx.at();
    pseudo("ReleaseSemaphore", handle)?;
    let Some(Object::Semaphore(object)) = ctx.core().handles.get(Handle(handle)) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    if count.cast_signed() <= 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let before = match ctx.env().kernel.signal(process, object, SignalOp::Add(u64::from(count))) {
        Ok(before) => before,
        Err(kome::Error::Refused(kome::Refusal::SignalOverflow)) => return ctx.fail(WinError::TOO_MANY_POSTS, FALSE),
        Err(error) => return Err(End::from(error)),
    };
    if previous != 0 {
        let before = u32::try_from(before).unwrap_or(u32::MAX);
        if let Err(fault) = abi::write_u32(ctx.process(), ctx.env(), Va::new(previous), before).or_fault()? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(TRUE))
}
