//! セマフォ (kernel32 の `CreateSemaphore*`・`OpenSemaphore*`・`ReleaseSemaphore`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! 残りの数を kome の合図 (待ちが成立するたびに 1 減る、上限は最大の数) の数にする。SDL 1.2 の
//! waveOut の音は、出し終えた区画ごとに ReleaseSemaphore し、音のスレッドがそれを待つ
//! (guest/semaphore.golden)。

use kome::{ObjectId, SignalOp};
use sake_num::Clamped;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::args::{AccessMask, Ansi, Bool32, Flags, Number, TextIn, Wide};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::named::{self, Recipe};
use crate::win::kernel32::objects::NameIn;
use crate::win::kernel32::rights::Kind;

/// セマフォの関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateSemaphoreA", create_semaphore_a),
    api!(Kernel32, "CreateSemaphoreW", create_semaphore_w),
    api!(Kernel32, "CreateSemaphoreExA", create_semaphore_ex_a),
    api!(Kernel32, "CreateSemaphoreExW", create_semaphore_ex_w),
    api!(Kernel32, "OpenSemaphoreA", open_semaphore_a),
    api!(Kernel32, "OpenSemaphoreW", open_semaphore_w),
    api!(Kernel32, "ReleaseSemaphore", release_semaphore),
];

/// `CreateSemaphoreA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 始めの数 `first`・最大の数 `most` のセマフォの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name): (Va, Number, Number, TextIn<Ansi>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateSemaphoreA", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 始めの数 `first`・最大の数 `most` のセマフォの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests syncw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_semaphore_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name): (Va, Number, Number, TextIn<Wide>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateSemaphoreW", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreExA`。
///
/// # 契約
/// - 拒む: [`create_ex`] の拒むもの
/// - 後: [`create_ex`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_ex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_semaphore_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name, flags, access): (Va, Number, Number, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    create_ex(ctx, "CreateSemaphoreExA", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 }, (flags, access))
}

/// `CreateSemaphoreExW`。
///
/// # 契約
/// - 拒む: [`create_ex`] の拒むもの
/// - 後: [`create_ex`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_ex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_semaphore_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name, flags, access): (Va, Number, Number, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    create_ex(ctx, "CreateSemaphoreExW", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 }, (flags, access))
}

/// 旗 `flags` と権利 `access` のセマフォ `recipe` を作る (CreateSemaphoreEx)。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 0 でない旗は ERROR_INVALID_PARAMETER で NULL、他は [`named::create`] の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (Va, NameIn), Recipe, (Flags, AccessMask)) -> Result<Reply, End>)]
fn create_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, place: (Va, NameIn), recipe: Recipe, (flags, access): (Flags, AccessMask)) -> Result<Reply, End> {
    if flags.0 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    named::create(ctx, api, place, recipe, access)
}

/// 始めの数 `first` と最大の数 `most` のセマフォを作れるか (どちらも符号つき)。
///
/// # 契約
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までにあれば真 @kani(semaphore_counts)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
pub(super) const fn countable(first: u32, most: u32) -> bool {
    let (first, most) = (first.cast_signed(), most.cast_signed());
    most > 0 && first >= 0 && first <= most
}

/// `OpenSemaphoreA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: セマフォの [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    named::open(ctx, "OpenSemaphoreA", Kind::Semaphore, (access, inherit, name.into()))
}

/// `OpenSemaphoreW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: セマフォの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_semaphore_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    named::open(ctx, "OpenSemaphoreW", Kind::Semaphore, (access, inherit, name.into()))
}

/// `ReleaseSemaphore(セマフォ, 増やす数, 前の数の書き先)`。
///
/// # 契約
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: 数を `count` 増やし、前の数を書いて (NULL なら書かず) TRUE。正でない `count` は ERROR_INVALID_PARAMETER、最大の数を超えるなら数を変えずに ERROR_TOO_MANY_POSTS、セマフォでなければ ERROR_INVALID_HANDLE で FALSE。前の数を書けなければ access violation (数は増えたまま)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を増やした後で前の数を書く途中で止まる
/// - 順序: 数を増やしてから前の数を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Va)) -> Result<Reply, End>)]
fn release_semaphore(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, count, previous): (Handle, Number, Va)) -> Result<Reply, End> {
    pseudo("ReleaseSemaphore", handle.0)?;
    let Some(Object::Semaphore(semaphore)) = ctx.core().handles.get(handle) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    if let Err(error) = semaphore.rights.changes() {
        return ctx.fail(error, FALSE);
    }
    if count.0.cast_signed() <= 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let before = match raise(ctx, semaphore.object, count.0)? {
        Ok(before) => before,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if previous.get() != 0 {
        let before = u32::clamped(before);
        if let Err(reply) = ctx.write_or_raise(previous, &before.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// セマフォ `object` の数を `count` 増やす (ReleaseSemaphore)。
///
/// # 契約
/// - 拒む: 最大の数を超えれば ERROR_TOO_MANY_POSTS (数は変えない)、kome の他の失敗は `End`
/// - 後: 増やす前の数 @test(sake::guests semaphore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome が合図の途中で止まる
///
/// 篩型で絞らない: 数はどの値でも (上限は kome が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ObjectId, u32) -> Result<Result<u64, WinError>, End>)]
pub(super) fn raise(ctx: &mut Ctx<'_, '_, Kernel32>, object: ObjectId, count: u32) -> Result<Result<u64, WinError>, End> {
    let process = ctx.process();
    match ctx.env().kernel.signal(process, object, SignalOp::Add(u64::from(count))) {
        Ok(before) => Ok(Ok(before)),
        Err(kome::Error::Refused(kome::Refusal::SignalOverflow)) => Ok(Err(WinError::TOO_MANY_POSTS)),
        Err(error) => Err(End::from(error)),
    }
}

#[cfg(kani)]
mod proofs;
