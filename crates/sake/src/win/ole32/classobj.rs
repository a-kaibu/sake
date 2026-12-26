//! 登録したクラスのオブジェクト (`CoRegisterClassObject`・`CoRevokeClassObject`・`CoGetClassObject`)。表は `sake-ole32-core`。
//!
//! 全て Windows 実機 (guest/cocls.golden) で測った。
//! - 初期化していないスレッドは CO_E_NOTINITIALIZED。CoSuspendClassObjects と CoResumeClassObjects はいつでも S_OK で、進程内の
//!   要求は止まらない。
//! - 登録は AddRef を一回呼ぶ。取り消しは IMarshal と IUnknown を QueryInterface し、二回 Release する。知らないクッキーは S_OK。
//! - 取り出しは AddRef、求める IID の QueryInterface、Release の順で呼び、最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする。
//!   CoCreateInstance は IClassFactory を取り出し、CreateInstance を呼んでから、取り出したものを Release する。
//! - ほかのプロセスへの取り出しは COM の代理を通る (測っていない)。登録と別のスレッドからの呼び出しも測っていない。

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_ole32_core::classes::{Check, Clsid, Table, check};
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Flags, Number, ValueType};
use crate::win::callback::{Arg, Then};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::{S_OK, com_out, guid};

use super::activate::{Context, read_guid};
use super::object::{Method, call};

/// クラスのオブジェクトの関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "CoRegisterClassObject", co_register_class_object),
    api!(Ole32, "CoRevokeClassObject", co_revoke_class_object),
    api!(Ole32, "CoSuspendClassObjects", class_objects_gate),
    api!(Ole32, "CoResumeClassObjects", class_objects_gate),
    api!(Ole32, "CoGetClassObject", co_get_class_object),
];

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// REGDB_E_CLASSNOTREG。
const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// CLSCTX_LOCAL_SERVER。
const LOCAL_SERVER: u32 = 4;
/// IID_IUnknown。
const IID_UNKNOWN: [u8; 16] = guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// IID_IMarshal。
const IID_MARSHAL: [u8; 16] = guid(3, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// IID_IClassFactory。
const IID_CLASS_FACTORY: [u8; 16] = guid(1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// REGCLS_AGILE のときに最初に尋ねる口 {334D391F-0E79-3B15-C9FF-EAC65DD07C42}。
const IID_AGILE: [u8; 16] = [0x1F, 0x39, 0x4D, 0x33, 0x79, 0x0E, 0x15, 0x3B, 0xC9, 0xFF, 0xEA, 0xC6, 0x5D, 0xD0, 0x7C, 0x42];

/// 登録の表と、登録したスレッド。
#[derive(Debug, Default, Save)]
pub struct Classes {
    /// 表。
    #[save(1)]
    table: Table,
    /// 表の登録をしたスレッド。
    #[save(2)]
    owner: Option<ThreadId>,
}

impl Classes {
    /// スレッド `thread` が表を使えるか (登録が無いか、登録したスレッドか)。
    fn open_to(&self, thread: ThreadId) -> bool {
        self.table.is_empty() || self.owner == Some(thread)
    }

    /// 文脈 `context` の要求が、クラス `class` をほかのプロセスへの登録から受けるか (受けるなら代理を通るので測っていない)。
    fn through_proxy(&self, class: &Clsid, context: u32) -> bool {
        context & LOCAL_SERVER != 0 && self.table.serves_locally(class)
    }
}

/// 取り出したクラスのオブジェクトで作るインスタンス。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Instance {
    /// 求める IID の番地。
    #[save(1)]
    iid: u32,
    /// 出力先。
    #[save(2)]
    out: u32,
}

/// 取り消しを終えた後。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum After {
    /// S_OK を返す (CoRevokeClassObject)。
    #[save(1)]
    Answer,
    /// エラーの情報を手放す (最後の CoUninitialize)。
    #[save(2)]
    LetGo,
}

/// 取り消す登録の残り。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Revocation {
    /// 今取り消しているオブジェクト。
    #[save(1)]
    object: u32,
    /// この後に取り消すオブジェクト (後ろから取る)。
    #[save(2)]
    later: Vec<u32>,
    /// 全て取り消した後。
    #[save(3)]
    after: After,
}

/// オブジェクトの関数が戻った後の続き。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub enum Step {
    /// 取り出すオブジェクトを AddRef した。
    #[save(1)]
    Held {
        /// クラスのオブジェクト。
        #[save(1)]
        object: u32,
        /// 求める IID の番地 (インスタンスを作るときは使わない)。
        #[save(2)]
        iid: u32,
        /// CoGetClassObject の出力先 (インスタンスを作るときは使わない)。
        #[save(3)]
        out: u32,
        /// 作るインスタンス。
        #[save(4)]
        instance: Option<Instance>,
    },
    /// QueryInterface を頼んだ。
    #[save(2)]
    Asked {
        /// クラスのオブジェクト。
        #[save(1)]
        object: u32,
        /// 作るインスタンス。
        #[save(2)]
        instance: Option<Instance>,
    },
    /// 取り出しの AddRef を Release した。
    #[save(3)]
    Gotten {
        /// QueryInterface の答え。
        #[save(1)]
        answer: u32,
        /// 取り出した口 (インスタンスを作るとき)。
        #[save(2)]
        factory: u32,
        /// 作るインスタンス。
        #[save(3)]
        instance: Option<Instance>,
    },
    /// CreateInstance を呼んだ。
    #[save(4)]
    Made {
        /// Release する IClassFactory。
        #[save(1)]
        factory: u32,
    },
    /// 最後の関数が戻った。最後のエラーを置いて `answer` を返す。
    #[save(5)]
    Finished {
        /// 関数の答え。
        #[save(1)]
        answer: u32,
    },
    /// REGCLS_AGILE の口を尋ねた。
    #[save(6)]
    Agile {
        /// クラスのオブジェクト。
        #[save(1)]
        object: u32,
        /// IMarshal も尋ね終えた。
        #[save(2)]
        marshal: bool,
    },
    /// 取り消すオブジェクトに IMarshal を尋ねた。
    #[save(7)]
    Marshals(#[save(1)] Box<Revocation>),
    /// 取り消すオブジェクトに IUnknown を尋ねた。
    #[save(8)]
    Identity(#[save(1)] Box<Revocation>),
    /// IUnknown の参照を Release した。
    #[save(9)]
    Unasked(#[save(1)] Box<Revocation>),
    /// 登録の参照を Release した。
    #[save(10)]
    Dropped(#[save(1)] Box<Revocation>),
}

/// `object` に `iid` の口を尋ね、`out` へ書かせて、`step` へ進む答え。
fn query(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, iid: Arg, out: Arg, step: Step) -> Result<Reply, End> {
    call(ctx, object, Method::Query, vec![iid, out], Then::ClassObject(step))
}

/// `iid` の 16 バイトを渡し、書き戻しを読む場所に口を書かせて尋ねる答え。
fn probe(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, iid: [u8; 16], step: Step) -> Result<Reply, End> {
    query(ctx, object, Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4]), step)
}

/// `object` を AddRef か Release して、`step` へ進む答え。
fn count(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, method: Method, step: Step) -> Result<Reply, End> {
    call(ctx, object, method, Vec::new(), Then::ClassObject(step))
}

/// 取り消しの最初の呼び出し。
fn revoke(ctx: &mut Ctx<'_, '_, Ole32>, revocation: Box<Revocation>) -> Result<Reply, End> {
    probe(ctx, revocation.object, IID_MARSHAL, Step::Marshals(revocation))
}

/// 呼んだスレッドの最後の CoUninitialize で残る登録を取り消してから、エラーの情報を手放す答え。
///
/// # 契約
/// - 拒む: ほかのスレッドが COM を初期化したままなら (どの登録が残るか測っていない) `Unsupported`
/// - 後: このスレッドの登録を新しいものから取り消し、エラーの情報を手放して 0 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から消した後で止まる
pub(super) fn apartment_ends(ctx: &mut Ctx<'_, '_, Ole32>, last: bool) -> Result<Reply, End> {
    let thread = ctx.thread();
    if ctx.dll().classes.table.is_empty() || ctx.dll().classes.owner != Some(thread) {
        return super::errinfo::let_go(ctx);
    }
    if !last {
        return Err(unsupported("CoUninitialize", Ole32Case::ClassOtherThread));
    }
    let mut later = ctx.dll_mut().classes.table.drain();
    later.reverse();
    next(ctx, later, After::LetGo)
}

/// 残り `later` の後ろの一つを取り消す。残りが無ければ `after` をする。
fn next(ctx: &mut Ctx<'_, '_, Ole32>, mut later: Vec<u32>, after: After) -> Result<Reply, End> {
    match (later.pop(), after) {
        (Some(object), _) => revoke(ctx, Box::new(Revocation { object, later, after })),
        (None, After::Answer) => Ok(Reply::Return(S_OK)),
        (None, After::LetGo) => super::errinfo::let_go(ctx),
    }
}

/// クラス `class` の登録を進程内の要求として取り出し、`instance` があれば作る答え。見える登録が無ければ `None`。
///
/// # 契約
/// - 拒む: 登録と別のスレッドは `Unsupported`
/// - 後: 見える登録があれば AddRef から始め、一度きりなら使い切る @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一度きりの登録を使い切った後で止まる
pub(super) fn take(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, class: &Clsid, iid: u32, out: u32, instance: Option<Instance>) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    if !ctx.dll().classes.open_to(thread) {
        return Err(unsupported(api, Ole32Case::ClassOtherThread));
    }
    let Some(object) = ctx.dll_mut().classes.table.take(class) else { return Ok(None) };
    count(ctx, object, Method::Keep, Step::Held { object, iid, out, instance }).map(Some)
}

/// CoCreateInstance が登録したクラスから作るインスタンス。
pub(super) const fn instance(iid: u32, out: u32) -> Instance {
    Instance { iid, out }
}

/// 文脈 `context` の要求が代理を通るか ([`Classes::through_proxy`])。
///
/// # 契約
/// - 拒む: ほかのプロセスへの登録を受ける要求は `Unsupported`
/// - 後: そうでなければ何もしない @test(sake::guests cocls::the_default_host_matches_windows)
pub(super) fn refuse_proxy(ctx: &Ctx<'_, '_, Ole32>, api: &'static str, class: &Clsid, context: u32) -> Result<(), End> {
    if ctx.dll().classes.through_proxy(class, context) { Err(unsupported(api, Ole32Case::ClassProxy)) } else { Ok(()) }
}

/// このプロセスがクラス `class` を登録したことがあるか。
pub(super) fn registered_once(ctx: &Ctx<'_, '_, Ole32>, class: &Clsid) -> bool {
    ctx.dll().classes.table.knows(class)
}

/// オブジェクトの関数が `result` を返し、書き戻しの中身が `contents` の後の続き。
///
/// # 契約
/// - 拒む: 測っていない答え (IMarshal を持つ、IUnknown を断る、REGCLS_AGILE の口を持つ) は `Unsupported`
/// - 後: 冒頭の順に呼び進め、最後に関数の答え @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録を消した後で止まる
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, Ole32>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let accepted = result.cast_signed() >= 0;
    let written = contents.get(1).and_then(|bytes| <[u8; 4]>::try_from(bytes.as_slice()).ok()).map(u32::from_le_bytes).absent(Absent::PastEnd, 0);
    match step {
        Step::Held { object, iid, out, instance } => held(ctx, object, (iid, out), instance),
        Step::Asked { object, instance } => count(ctx, object, Method::Release, Step::Gotten { answer: result, factory: written, instance }),
        Step::Gotten { answer, factory, instance } => gotten(ctx, answer, factory, instance),
        Step::Made { factory } => count(ctx, factory, Method::Release, Step::Finished { answer: result }),
        Step::Finished { answer } => finish(ctx, answer),
        Step::Agile { object, marshal } => agile(ctx, object, marshal, accepted),
        Step::Marshals(revocation) => marshals(ctx, revocation, accepted),
        Step::Identity(revocation) => identity(ctx, revocation, accepted.then_some(written)),
        Step::Unasked(revocation) => unasked(ctx, revocation),
        Step::Dropped(revocation) => dropped(ctx, *revocation),
    }
}

/// AddRef した後: CoGetClassObject は呼んだ人の IID と出力先で、CoCreateInstance は IClassFactory を自分の場所へ尋ねる。
fn held(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, (iid, out): (u32, u32), instance: Option<Instance>) -> Result<Reply, End> {
    let step = Step::Asked { object, instance };
    if instance.is_some() { probe(ctx, object, IID_CLASS_FACTORY, step) } else { query(ctx, object, Arg::Value(iid), Arg::Value(out), step) }
}

/// 取り出しを終えた後: 作るインスタンスがあり、取り出せていれば CreateInstance を呼ぶ。
fn gotten(ctx: &mut Ctx<'_, '_, Ole32>, answer: u32, factory: u32, instance: Option<Instance>) -> Result<Reply, End> {
    match instance {
        Some(instance) if answer.cast_signed() >= 0 => {
            let rest = vec![Arg::Value(0), Arg::Value(instance.iid), Arg::Value(instance.out)];
            call(ctx, factory, Method::CreateInstance, rest, Then::ClassObject(Step::Made { factory }))
        }
        Some(_) | None => finish(ctx, answer),
    }
}

/// REGCLS_AGILE の口、続けて IMarshal を尋ね、どちらも断られれば E_INVALIDARG。
fn agile(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, marshal: bool, accepted: bool) -> Result<Reply, End> {
    if accepted {
        return Err(unsupported("CoRegisterClassObject", Ole32Case::ClassAgile));
    }
    if marshal { Ok(Reply::Return(E_INVALIDARG)) } else { probe(ctx, object, IID_MARSHAL, Step::Agile { object, marshal: true }) }
}

/// IMarshal を断られたら IUnknown を尋ねる。
fn marshals(ctx: &mut Ctx<'_, '_, Ole32>, revocation: Box<Revocation>, accepted: bool) -> Result<Reply, End> {
    if accepted {
        return Err(unsupported("CoRevokeClassObject", Ole32Case::ClassMarshals));
    }
    let object = revocation.object;
    probe(ctx, object, IID_UNKNOWN, Step::Identity(revocation))
}

/// 答えた IUnknown を Release する。
fn identity(ctx: &mut Ctx<'_, '_, Ole32>, revocation: Box<Revocation>, unknown: Option<u32>) -> Result<Reply, End> {
    let unknown = unknown.ok_or(unsupported("CoRevokeClassObject", Ole32Case::ClassMarshals))?;
    count(ctx, unknown, Method::Release, Step::Unasked(revocation))
}

/// 登録の参照を Release する。
fn unasked(ctx: &mut Ctx<'_, '_, Ole32>, revocation: Box<Revocation>) -> Result<Reply, End> {
    let object = revocation.object;
    count(ctx, object, Method::Release, Step::Dropped(revocation))
}

/// 一つを取り消し終えた後。
fn dropped(ctx: &mut Ctx<'_, '_, Ole32>, revocation: Revocation) -> Result<Reply, End> {
    let Revocation { later, after, object: _ } = revocation;
    next(ctx, later, after)
}

/// 取り出しを終える: 最後のエラーを置いて `answer` を返す。
fn finish(ctx: &mut Ctx<'_, '_, Ole32>, answer: u32) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    Ok(Reply::Return(answer))
}

/// `CoRegisterClassObject(クラス, オブジェクト, 文脈, 旗, クッキー)`。
///
/// # 契約
/// - 拒む: 測っていない文脈と旗、登録と別のスレッド、書けない出力先は `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録した後で止まる
fn co_register_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (clsid, object, context, flags, cookie): (Va, Va, ValueType, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "CoRegisterClassObject";
    let thread = ctx.thread();
    let missing = object.get() == 0 || cookie.get() == 0;
    if !ctx.dll().co_init.initialized(thread) {
        return if missing { Err(unsupported(API, Ole32Case::ClassArguments)) } else { Ok(Reply::Return(CO_E_NOTINITIALIZED)) };
    }
    if cookie.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    com_out(ctx.process(), ctx.env(), API, cookie.get(), &[0; 4])?;
    if missing {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match check(context.0, flags.0) {
        Check::Refuse => Ok(Reply::Return(E_INVALIDARG)),
        Check::Unmeasured => Err(unsupported(API, Ole32Case::ClassArguments)),
        Check::Agile => probe(ctx, object.get(), IID_AGILE, Step::Agile { object: object.get(), marshal: false }),
        Check::Accept => {
            let class = read_guid(ctx, API, clsid.get())?;
            if !ctx.dll().classes.open_to(thread) {
                return Err(unsupported(API, Ole32Case::ClassOtherThread));
            }
            let classes = &mut ctx.dll_mut().classes;
            classes.owner = Some(thread);
            let issued = classes.table.register(class, object.get(), context.0, flags.0).ok_or(unsupported(API, Ole32Case::InitCountExhausted))?;
            com_out(ctx.process(), ctx.env(), API, cookie.get(), &issued.to_le_bytes())?;
            call(ctx, object.get(), Method::Keep, Vec::new(), Then::Value(S_OK))
        }
    }
}

/// `CoRevokeClassObject(クッキー)`。
///
/// # 契約
/// - 拒む: 登録と別のスレッドは `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録を消した後で止まる
fn co_revoke_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (cookie,): (Number,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    if !ctx.dll().co_init.initialized(thread) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    if !ctx.dll().classes.open_to(thread) {
        return Err(unsupported("CoRevokeClassObject", Ole32Case::ClassOtherThread));
    }
    match ctx.dll_mut().classes.table.revoke(cookie.0) {
        Some(object) => revoke(ctx, Box::new(Revocation { object, later: Vec::new(), after: After::Answer })),
        None => Ok(Reply::Return(S_OK)),
    }
}

/// `CoSuspendClassObjects()` と `CoResumeClassObjects()`。止まるのはほかのプロセスからの要求だけで、sake にほかのプロセスへの登録の
/// 取り出しは無いので、どちらも S_OK を返すだけ。
const fn class_objects_gate(_ctx: &mut Ctx<'_, '_, Ole32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(S_OK))
}

/// `CoGetClassObject(クラス, 文脈, サーバ, IID, 出力先)`。
///
/// # 契約
/// - 拒む: サーバの指定、NULL の出力先、測っていない文脈、登録したことのないクラス、代理を通る要求は `Unsupported`
/// - 後: 冒頭の規則 @test(sake::guests cocls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
fn co_get_class_object(ctx: &mut Ctx<'_, '_, Ole32>, (clsid, context, server, iid, out): (Va, ValueType, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CoGetClassObject";
    let thread = ctx.thread();
    let initialized = ctx.dll().co_init.initialized(thread);
    let first = ctx.dll_mut().co_init.first_activation();
    if server.get() != 0 || out.get() == 0 {
        return Err(unsupported(API, Ole32Case::ClassArguments));
    }
    com_out(ctx.process(), ctx.env(), API, out.get(), &[0; 4])?;
    if !initialized {
        if first {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    let class = read_guid(ctx, API, clsid.get())?;
    let error = match Context::of(context.0).ok_or(unsupported(API, Ole32Case::ClassArguments))? {
        Context::NoServer => WinError::SXS_KEY_NOT_FOUND,
        Context::LocalServer => {
            refuse_proxy(ctx, API, &class, context.0)?;
            WinError::INVALID_PARAMETER
        }
        Context::InProcess => {
            if let Some(reply) = take(ctx, API, &class, iid.get(), out.get(), None)? {
                return Ok(reply);
            }
            refuse_proxy(ctx, API, &class, context.0)?;
            WinError::SXS_KEY_NOT_FOUND
        }
    };
    if !registered_once(ctx, &class) {
        return Err(unsupported(API, Ole32Case::UnknownClass));
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(REGDB_E_CLASSNOTREG))
}
