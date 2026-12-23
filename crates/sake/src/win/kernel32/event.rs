//! イベント (kernel32 の CreateEventA・CreateEventW・OpenEventA・OpenEventW・SetEvent・ResetEvent)。名前は [`crate::win::objects`] の名前空間にある。

use crate::win::cases::Kernel32Case;
use kome::{
    Resource, SignalMode, SignalOp, SignalSpec,
};

use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::objects::{self, Name, Shared};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::Reply;
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "CreateEventA", create_event_a),
    api!(Kernel32, "CreateEventW", create_event_w),
    api!(Kernel32, "OpenEventA", open_event_a),
    api!(Kernel32, "OpenEventW", open_event_w),
    api!(Kernel32, "SetEvent", set_event),
    api!(Kernel32, "ResetEvent", reset_event),
];

/// 名前 `name` の、手動か (`manual`)・初めに立つか (`initial`) のイベントを作るか開く (CreateEventA・CreateEventW)。
///
/// # 契約
/// - 拒む: セキュリティ属性の指定なら `End`。ハンドルが尽きれば (イベントを放してから) `Limit`
/// - 後: 無いディレクトリの下の名前は ERROR_PATH_NOT_FOUND で 0。同じ名前のイベントがあれば新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS。同じ名前の mutex かセマフォがあれば ERROR_INVALID_HANDLE で 0 @test(sake::guests namedmutex::the_default_host_matches_windows)。無ければ手動か自動の、初めの状態のイベントを作ってハンドルを返す (最後のエラーは 0) @test(sake::guests syncw::the_default_host_matches_windows) @test(sake::guests eventw::the_default_host_matches_windows)。kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — イベントを作った後でハンドルが尽きれば放してから止まる。最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, u32, u32), Name) -> Result<Reply, End>)]
fn create_event(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (security, manual, initial): (u32, u32, u32), name: Name) -> Result<Reply, End> {
    if security != 0 {
        return Err(unsupported(api, Kernel32Case::SecurityAttributesGiven));
    }
    if matches!(name, Name::MissingDirectory) {
        return ctx.fail(WinError::PATH_NOT_FOUND, 0);
    }
    let name = name.given(api)?;
    match name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        Some(Shared::Event(object)) => {
            let Some(handle) = another_signal_handle(ctx, object, Object::Event, Shared::Event)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
            ctx.set_last_error(WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Mutex(_) | Shared::Semaphore(_) | Shared::Section(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    named_signal_handle(ctx, spec, Object::Event, Shared::Event, name)
}

/// `CreateEventA`。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前と [`create_event`] の拒むもの
/// - 後: 既定の ANSI コードページの名前の [`create_event`] の答え @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_event`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateEventA";
    let name = objects::read_name(ctx, API, name)?;
    create_event(ctx, API, (security, manual, initial), name)
}

/// `CreateEventW`。
///
/// # 契約
/// - 拒む: `read_name_wide` の拒む名前と [`create_event`] の拒むもの
/// - 後: UTF-16 の名前の [`create_event`] の答え (A 版の同じ名前と同じイベント) @test(sake::guests eventw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_event`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, initial, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateEventW";
    let name = objects::read_name_wide(ctx, API, name)?;
    create_event(ctx, API, (security, manual, initial), name)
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
/// - 後: イベントなら印を立てて TRUE (最後のエラーは変えない) @test(sake::guests resetevent::the_default_host_matches_windows)。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てるか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    mark("SetEvent", ctx, handle, Mark::Set)
}

/// # 契約
/// - 拒む: 疑似ハンドルか、kome の失敗なら `End`
/// - 後: イベントなら印を下ろして TRUE (最後のエラーは変えない) @test(sake::guests resetevent::the_default_host_matches_windows)。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を下ろすか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn reset_event(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    mark("ResetEvent", ctx, handle, Mark::Reset)
}

/// イベントの印の変え方。
#[derive(Clone, Copy)]
enum Mark {
    /// 立てる (SetEvent)。
    Set,
    /// 下ろす (ResetEvent)。
    Reset,
}

impl Mark {
    /// kome の合図に置く数。
    ///
    /// # 契約
    /// - 後: 立てるなら 1、下ろすなら 0
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u64)]
    const fn count(self) -> u64 {
        match self {
            Mark::Set => 1,
            Mark::Reset => 0,
        }
    }
}

/// イベント `handle` の印を `how` にする (SetEvent と ResetEvent)。
///
/// # 契約
/// - 拒む: 疑似ハンドルか、レジストリのキーのハンドルか、kome の失敗なら `End`
/// - 後: イベントなら印を `how` の数にして TRUE (最後のエラーは変えない)。他は ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を変えるか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<Kernel32>, u32, Mark) -> Result<Reply, End>)]
fn mark(api: &'static str, ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, how: Mark) -> Result<Reply, End> {
    let process = ctx.process();
    pseudo(api, handle)?;
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(object)) => {
            ctx.env().kernel.signal(process, object, SignalOp::Set(how.count()))?;
            Ok(Reply::Return(TRUE))
        }
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => {
            ctx.fail(WinError::INVALID_HANDLE, FALSE)
        }
    }
}

#[cfg(kani)]
mod proofs;

/// イベントとセマフォを開く権利 (EVENT_ALL_ACCESS と SEMAPHORE_ALL_ACCESS は同じ値。Windows で測った開く権利)。
const ALL_ACCESS: u32 = 0x001F_0003;

/// 名前で開く合図の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Signal {
    /// イベント。
    Event,
    /// セマフォ。
    Semaphore,
}

/// 名前つきのイベントかセマフォ (`kind`) を開く (`OpenEventA`・`OpenEventW`・`OpenSemaphoreA`)。
///
/// # 契約
/// - 拒む: ALL_ACCESS の他の権利と継ぐ印 (Windows で測っていない) は `Unsupported`
/// - 後: 名前の合図 (別のプロセスが作ったものも) をもう一つ保持した新しいハンドル (最後のエラーは変えない)、無い名前は
///   ERROR_FILE_NOT_FOUND で NULL (guest/semname.golden、guest/childproc.golden の子の `OpenEventA`)、NULL の名前は ERROR_INVALID_PARAMETER、空の名前と別の種類の名前は ERROR_INVALID_HANDLE で NULL (guest/openw.golden)。kome の資源が尽きれば
///   ERROR_NO_SYSTEM_RESOURCES で NULL @test(sake::guests semname::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests openw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, u32), Name, Signal) -> Result<Reply, End>)]
pub(super) fn open_signal(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (access, inherit): (u32, u32), name: Name, kind: Signal) -> Result<Reply, End> {
    if access != ALL_ACCESS {
        return Err(unsupported(api, Kernel32Case::UnmeasuredRights));
    }
    if inherit != 0 {
        return Err(unsupported(api, Kernel32Case::UnmeasuredInherit));
    }
    let text = match name {
        Name::Null => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Name::Empty => return ctx.fail(WinError::INVALID_HANDLE, 0),
        Name::MissingDirectory => return Err(unsupported(api, Kernel32Case::NameWithBackslash)),
        Name::Text(text) => text,
    };
    let found = ctx.dll().objects.find(&text);
    let opened = match (found, kind) {
        (None, Signal::Event | Signal::Semaphore) => return ctx.fail(WinError::FILE_NOT_FOUND, 0),
        (Some(Shared::Event(object)), Signal::Event) => another_signal_handle(ctx, object, Object::Event, Shared::Event)?,
        (Some(Shared::Semaphore(object)), Signal::Semaphore) => another_signal_handle(ctx, object, Object::Semaphore, Shared::Semaphore)?,
        (Some(Shared::Event(_) | Shared::Semaphore(_) | Shared::Mutex(_) | Shared::Section(_)), Signal::Event | Signal::Semaphore) => {
            return ctx.fail(WinError::INVALID_HANDLE, 0);
        }
    };
    match opened {
        Some(handle) => Ok(Reply::Return(handle.0)),
        None => ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0),
    }
}

/// `OpenEventA(権利, 継承, 名前)`。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前と [`open_signal`] の拒むもの
/// - 後: 既定の ANSI コードページの名前のイベントの [`open_signal`] の答え @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`open_signal`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_event_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenEventA";
    let name = objects::read_name(ctx, API, name)?;
    open_signal(ctx, API, (access, inherit), name, Signal::Event)
}

/// `OpenEventW(権利, 継承, 名前)`。
///
/// # 契約
/// - 拒む: `read_name_wide` の拒む名前と [`open_signal`] の拒むもの
/// - 後: UTF-16 の名前のイベントの [`open_signal`] の答え (A 版の同じ名前と同じイベント) @test(sake::guests openw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`open_signal`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_event_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenEventW";
    let name = objects::read_name_wide(ctx, API, name)?;
    open_signal(ctx, API, (access, inherit), name, Signal::Event)
}
