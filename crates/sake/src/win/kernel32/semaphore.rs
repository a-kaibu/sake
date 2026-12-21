//! セマフォ (kernel32 の `CreateSemaphoreA`・`CreateSemaphoreW`・`OpenSemaphoreA`・`ReleaseSemaphore` と、セマフォの `WaitForSingleObject`)。名前は
//! イベント・mutex と同じ名前空間 ([`crate::win::kernel32::objects`]) にある。
//!
//! 残りの数を kome の合図 (待ちが成立するたびに 1 減る、上限は最大の数) の数にする。SDL 1.2 の
//! waveOut の音は、出し終えた区画ごとに ReleaseSemaphore し、音のスレッドがそれを待つ
//! (guest/semaphore.golden)。

use crate::win::cases::Kernel32Case;
use kome::{SignalMode, SignalOp, SignalSpec};

use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::event::{another_signal_handle, named_signal_handle};
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::objects::{self, Name, Shared};

/// セマフォの関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateSemaphoreA", create_semaphore_a),
    api!(Kernel32, "CreateSemaphoreW", create_semaphore_w),
    api!(Kernel32, "OpenSemaphoreA", open_semaphore_a),
    api!(Kernel32, "ReleaseSemaphore", release_semaphore),
];

/// # 契約
/// - 拒む: [`create_semaphore`] の拒むもの
/// - 後: [`create_semaphore`] の答え @test(sake::guests semname::the_default_host_matches_windows) @test(sake::guests semaphore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_semaphore`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, initial, maximum, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    create_semaphore(ctx, "CreateSemaphoreA", security, (initial, maximum), (name, Chars::Ansi))
}

/// # 契約
/// - 拒む: [`create_semaphore`] の拒むもの
/// - 後: CreateSemaphoreA と同じ (名前は UTF-16) @test(sake::guests syncw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_semaphore`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_semaphore_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, initial, maximum, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    create_semaphore(ctx, "CreateSemaphoreW", security, (initial, maximum), (name, Chars::Wide))
}

/// 始めの数と最大の数の指定 `initial`・`maximum` のセマフォの数 (始め、最大)。
///
/// # 契約
/// - 拒む: 最大の数が正でないか、始めの数が 0 から最大の数までに無ければ None (どちらも符号つき)
/// - 後: 指定の数をそのまま @kani(semaphore_counts)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32) -> Option<(u32, u32)>)]
const fn counts(initial: u32, maximum: u32) -> Option<(u32, u32)> {
    let (first, most) = (initial.cast_signed(), maximum.cast_signed());
    if most <= 0 || first < 0 || first > most { None } else { Some((initial, maximum)) }
}

/// 名前 `name` (`chars` の文字) のセマフォを作るか開く (CreateSemaphoreA・CreateSemaphoreW)。
///
/// # 契約
/// - 拒む: セキュリティ属性の指定か、`read_name`・`read_name_wide` の拒む名前なら `End`。ハンドルが尽きれば `Limit`
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までなら: 同じ名前のセマフォがあればそのセマフォの新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS (数は見ない)、同じ名前のイベントか mutex があれば ERROR_INVALID_HANDLE で NULL、無ければその数のセマフォのハンドルを返す (最後のエラーは 0、NULL と空の名前は名前の無いセマフォ) @test(sake::guests semname::the_default_host_matches_windows) @test(sake::guests semaphore::the_default_host_matches_windows) @test(sake::guests syncw::the_default_host_matches_windows)。数の誤りは ERROR_INVALID_PARAMETER で NULL。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後でハンドルが尽きれば合図を放してから止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, (u32, u32), (u32, Chars)) -> Result<Reply, End>)]
fn create_semaphore(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: u32, (initial, maximum): (u32, u32), (name, chars): (u32, Chars)) -> Result<Reply, End> {
    if security != 0 {
        return Err(unsupported(api, Kernel32Case::SecurityAttributesGiven));
    }
    let Some((initial, maximum)) = counts(initial, maximum) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let name = match chars {
        Chars::Ansi => objects::read_name(ctx, api, name)?,
        Chars::Wide => objects::read_name_wide(ctx, api, name)?,
    }
    .given(api)?;
    match name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        Some(Shared::Semaphore(object)) => {
            let Some(handle) = another_signal_handle(ctx, object, Object::Semaphore, Shared::Semaphore)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
            ctx.set_last_error(WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Event(_) | Shared::Mutex(_) | Shared::Section(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let spec = SignalSpec::new(SignalMode::Consume, u64::from(maximum)).starting_at(u64::from(initial));
    named_signal_handle(ctx, spec, Object::Semaphore, Shared::Semaphore, name)
}

/// SEMAPHORE_ALL_ACCESS (Windows で測った開く権利)。
const SEMAPHORE_ALL_ACCESS: u32 = 0x001F_0003;

/// 名前つきのセマフォを開く。
///
/// # 契約
/// - 拒む: SEMAPHORE_ALL_ACCESS の他の権利、継ぐ印、NULL か空の名前、イベントか mutex の名前 (Windows で測っていない)、`read_name` の拒む名前は `Unsupported`
/// - 後: 名前のセマフォがあれば新しいハンドル (最後のエラーは変えない)、無い名前は ERROR_FILE_NOT_FOUND で NULL @test(sake::guests semname::the_default_host_matches_windows)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenSemaphoreA";
    if access != SEMAPHORE_ALL_ACCESS {
        return Err(unsupported(API, Kernel32Case::UnmeasuredRights));
    }
    if inherit != 0 {
        return Err(unsupported(API, Kernel32Case::UnmeasuredInherit));
    }
    let Name::Text(text) = objects::read_name(ctx, API, name)? else {
        return Err(unsupported(API, Kernel32Case::UnmeasuredOpenName));
    };
    match ctx.dll().objects.find(&text) {
        None => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Some(Shared::Semaphore(object)) => match another_signal_handle(ctx, object, Object::Semaphore, Shared::Semaphore)? {
            Some(handle) => Ok(Reply::Return(handle.0)),
            None => ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0),
        },
        Some(Shared::Event(_) | Shared::Mutex(_) | Shared::Section(_)) => Err(unsupported(API, Kernel32Case::UnmeasuredOpenName)),
    }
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
        if let Err(reply) = ctx.write_or_raise(Va::new(previous), &before.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
