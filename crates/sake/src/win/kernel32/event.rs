//! イベント (kernel32 の CreateEventA・SetEvent)。名前は [`crate::win::objects`] の名前空間にある。

use crate::win::cases::Kernel32Case;
use kome::{
    Resource, SignalMode, SignalOp, SignalSpec,
};

use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::objects::{self, Shared};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::Reply;
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreateEventA", create_event_a),
    api!(Kernel32, "SetEvent", set_event),
];

/// # 契約
/// - 拒む: セキュリティ属性の指定か `read_name` の拒む名前なら `End`。ハンドルが尽きれば (イベントを放してから) `Limit`
/// - 後: 同じ名前のイベントがあれば新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS。同じ名前の mutex かセマフォがあれば ERROR_INVALID_HANDLE で 0 @test(sake::guests namedmutex::the_default_host_matches_windows)。無ければ手動か自動の、初めの状態のイベントを作ってハンドルを返す (最後のエラーは 0)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — イベントを作った後でハンドルが尽きれば放してから止まる。最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateEventA";
    if security != 0 {
        return Err(unsupported(API, Kernel32Case::SecurityAttributesGiven));
    }
    let name = objects::read_name(ctx, API, name)?.given();
    match name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        Some(Shared::Event(object)) => {
            let Some(handle) = another_signal_handle(ctx, object, Object::Event, Shared::Event)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
            ctx.set_last_error(WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Mutex(_) | Shared::Semaphore(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    named_signal_handle(ctx, spec, Object::Event, Shared::Event, name)
}

/// 合図 `object` (名前空間では `shared`) の新しいハンドルを `wrap` で包んで作る (同じ名前で作るか開くとき)。
///
/// # 契約
/// - 前: `object` は名前空間に登録した合図 @caller
/// - 拒む: ハンドルが尽きれば (保持を放してから) `Limit`、登録が無ければ `state` の失敗
/// - 後: 合図をもう一つ保持して新しいハンドルを返し、名前空間のハンドルの数を一つ増やす。kome の資源が尽きて保持できなければ None (何も変えない) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば保持を放してから止まる
pub(super) fn another_signal_handle(ctx: &mut Ctx<'_, '_, Kernel32>, object: kome::ObjectId, wrap: fn(kome::ObjectId) -> Object, shared: fn(kome::ObjectId) -> Shared) -> Result<Option<Handle>, End> {
    let process = ctx.process();
    match or_limit(ctx.env().kernel.retain_object(process, object))? {
        Ok(()) => {}
        Err(_) => return Ok(None),
    }
    let handle = held_handle(ctx, object, wrap)?;
    ctx.dll_mut().objects.opened(shared(object))?;
    Ok(Some(handle))
}

/// [`signal_handle`] で合図を作り、名前 `name` (名前の無い合図は None) とともに名前空間に `shared` で登録する。
///
/// # 契約
/// - 前: `name` は名前空間に無い @caller
/// - 拒む: [`signal_handle`] の拒むもの、登録の矛盾は `state` の失敗
/// - 後: [`signal_handle`] の答え。作れたら名前空間のハンドルの数は 1 @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`signal_handle`] の失敗
pub(super) fn named_signal_handle(ctx: &mut Ctx<'_, '_, Kernel32>, spec: SignalSpec, wrap: fn(kome::ObjectId) -> Object, shared: fn(kome::ObjectId) -> Shared, name: Option<objects::ObjectName>) -> Result<Reply, End> {
    let made = signal_handle(ctx, spec, wrap)?;
    if let Reply::Return(handle) = made
        && let Some(Object::Event(object) | Object::Semaphore(object)) = ctx.core().handles.get(Handle(handle))
    {
        ctx.dll_mut().objects.insert(shared(object), name)?;
    }
    Ok(made)
}

/// 保持した合図 `object` を `wrap` で包んでハンドルの表に入れる。
///
/// # 契約
/// - 前: `object` はこのハンドルの分を保持している @caller
/// - 拒む: ハンドルが尽きれば保持を放してから `Limit`
/// - 後: 新しいハンドル @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 保持を放してから止まる
fn held_handle(ctx: &mut Ctx<'_, '_, Kernel32>, object: kome::ObjectId, wrap: fn(kome::ObjectId) -> Object) -> Result<Handle, End> {
    let process = ctx.process();
    let Some(handle) = ctx.parts().1.handles.insert(wrap(object)) else {
        ctx.env().kernel.release_object(process, object)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok(handle)
}

/// kome の合図を作り、`wrap` で包んだハンドルを返す (イベントとセマフォ)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 合図を作ってハンドルを返し、最後のエラーを 0 にする。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば作った合図を放してから止まる
fn signal_handle(ctx: &mut Ctx<'_, '_, Kernel32>, spec: SignalSpec, wrap: fn(kome::ObjectId) -> Object) -> Result<Reply, End> {
    let process = ctx.process();
    let Ok(object) = or_limit(ctx.env().kernel.create_object(process, spec))? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
    let handle = held_handle(ctx, object, wrap)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: イベントなら印を立てて TRUE。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てるか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    pseudo("SetEvent", handle)?;
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(object)) => {
            ctx.env().kernel.signal(process, object, SignalOp::Set(1))?;
            Ok(Reply::Return(TRUE))
        }
        Some(Object::Key(_)) => Err(unsupported("SetEvent", Kernel32Case::RegistryKeyHandle)),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_)) | None => {
            ctx.fail(WinError::INVALID_HANDLE, FALSE)
        }
    }
}
