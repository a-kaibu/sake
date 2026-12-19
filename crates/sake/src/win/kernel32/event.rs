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
/// - 後: 同じ名前のイベントがあれば新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS。同じ名前の mutex があれば ERROR_INVALID_HANDLE で 0 @test(sake::guests namedmutex::the_default_host_matches_windows)。無ければ手動か自動の、初めの状態のイベントを作ってハンドルを返す (最後のエラーは 0)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — イベントを作った後でハンドルが尽きれば放してから止まる。最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let process = ctx.process();
    const API: &str = "CreateEventA";
    if security != 0 {
        return Err(unsupported(API, Kernel32Case::SecurityAttributesGiven));
    }
    let name = objects::read_name(ctx.process(), ctx.env(), API, name)?.given();
    match name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        Some(Shared::Event(object)) => {
            match or_limit(ctx.env().kernel.retain_object(process, object))? {
                Ok(()) => {}
                Err(_) => return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0),
            }
            let Some(handle) = ctx.parts().1.handles.insert(Object::Event(object)) else {
                ctx.env().kernel.release_object(process, object)?;
                return Err(End::Limit(Resource::HostMemory));
            };
            ctx.dll_mut().objects.opened(Shared::Event(object))?;
            ctx.set_last_error(WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Mutex(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    let made = signal_handle(ctx, spec, Object::Event)?;
    if let Reply::Return(handle) = made
        && let Some(Object::Event(object)) = ctx.core().handles.get(Handle(handle))
    {
        ctx.dll_mut().objects.insert(Shared::Event(object), name)?;
    }
    Ok(made)
}

/// kome の合図を作り、`wrap` で包んだハンドルを返す (イベントとセマフォ)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 合図を作ってハンドルを返し、最後のエラーを 0 にする。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば作った合図を放してから止まる
pub(super) fn signal_handle(ctx: &mut Ctx<'_, '_, Kernel32>, spec: SignalSpec, wrap: fn(kome::ObjectId) -> Object) -> Result<Reply, End> {
    let process = ctx.process();
    let object = match or_limit(ctx.env().kernel.create_object(process, spec))? {
        Ok(object) => object,
        Err(_) => return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0),
    };
    let Some(handle) = ctx.parts().1.handles.insert(wrap(object)) else {
        ctx.env().kernel.release_object(process, object)?;
        return Err(End::Limit(Resource::HostMemory));
    };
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
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_)) | None => {
            ctx.fail(WinError::INVALID_HANDLE, FALSE)
        }
    }
}
