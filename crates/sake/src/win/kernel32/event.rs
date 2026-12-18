//! イベント (kernel32 の CreateEventA・SetEvent)。名前は [`crate::win::objects`] の名前空間にある。

use kome::{
    Resource, SignalMode, SignalOp, SignalSpec,
};

use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::objects::{self, Shared};
use crate::win::api::{Api, At, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::{Env, Reply, Windows};
use crate::end::{End, or_limit};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!("kernel32", "CreateEventA", create_event_a),
    api!("kernel32", "SetEvent", set_event),
];

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性の指定か `read_name` の拒む名前なら `End`。ハンドルが尽きれば (イベントを放してから) `Limit`
/// - 後: 同じ名前のイベントがあれば新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS。同じ名前の mutex があれば ERROR_INVALID_HANDLE で 0 @test(sake::namedmutex namedmutex::the_default_host_matches_windows)。無ければ手動か自動の、初めの状態のイベントを作ってハンドルを返す (最後のエラーは 0)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で 0
/// - 変える: env, win
/// - 失敗: 変えうる env — イベントを作った後でハンドルが尽きれば放してから止まる。最後のエラーを書く途中で止まる
fn create_event_a(win: &mut Windows, env: &mut Env<'_>, at: At, [security, manual, initial, name]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CreateEventA";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    let name = objects::read_name(win, env, API, name)?.given();
    match name.as_ref().and_then(|name| win.kernel32.objects.find(name)) {
        Some(Shared::Event(object)) => {
            match or_limit(env.kernel.retain_object(win.core.process, object))? {
                Ok(()) => {}
                Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
            }
            let Some(handle) = win.core.handles.insert(Object::Event(object)) else {
                env.kernel.release_object(win.core.process, object)?;
                return Err(End::Limit(Resource::HostMemory));
            };
            win.kernel32.objects.opened(Shared::Event(object))?;
            win.set_last_error(env, at.thread, WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Mutex(_)) => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    let made = signal_handle(win, env, at, spec, Object::Event)?;
    if let Reply::Return(handle) = made
        && let Some(Object::Event(object)) = win.core.handles.get(Handle(handle))
    {
        win.kernel32.objects.insert(Shared::Event(object), name)?;
    }
    Ok(made)
}

/// kome の合図を作り、`wrap` で包んだハンドルを返す (イベントとセマフォ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 合図を作ってハンドルを返し、最後のエラーを 0 にする。合図を作れなければ ERROR_NO_SYSTEM_RESOURCES で NULL
/// - 変える: env, win
/// - 失敗: 変えうる env — ハンドルが尽きれば作った合図を放してから止まる
pub(super) fn signal_handle(win: &mut Windows, env: &mut Env<'_>, at: At, spec: SignalSpec, wrap: fn(kome::ObjectId) -> Object) -> Result<Reply, End> {
    let object = match or_limit(env.kernel.create_object(win.core.process, spec))? {
        Ok(object) => object,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
    };
    let Some(handle) = win.core.handles.insert(wrap(object)) else {
        env.kernel.release_object(win.core.process, object)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: イベントなら印を立てて TRUE。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 印を立てるか最後のエラーを書く途中で止まる
fn set_event(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    pseudo("SetEvent", handle)?;
    match win.core.handles.get(Handle(handle)) {
        Some(Object::Event(object)) => {
            env.kernel.signal(win.core.process, object, SignalOp::Set(1))?;
            Ok(Reply::Return(TRUE))
        }
        Some(Object::Key(_)) => Err(unsupported("SetEvent", "レジストリのキーのハンドル")),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_)) | None => {
            win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE)
        }
    }
}
