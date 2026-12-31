//! クラスのオブジェクトの作成 (ole32 の `CoCreateInstance`)。
//!
//! sake が作れるクラスは、本体のものが [`Class::of`] の表に、葉の DLL のものがその定め ([`Catalog`](crate::registry::Catalog)) に並ぶ。Windows に
//! どのクラスが登録されているかは機械ごとに違うので、表に無いクラスは「登録が無い」と答えずに止まる。
//!
//! 全て Windows 実機 (guest/comdsound.golden・guest/comgraph.golden・guest/taskbar.golden) で測った。
//! - COM を初期化していないスレッドは、クラスに関わらず CO_E_NOTINITIALIZED で出力先を NULL にする。プロセスで最初の
//!   CoCreateInstance のときだけ最後のエラーを 0 にし、他は変えない。
//! - 出力先の NULL は E_INVALIDARG で、最後のエラーは変えない。
//! - 進程内のサーバ (CLSCTX_INPROC_SERVER) を含まない文脈は REGDB_E_CLASSNOTREG、集約は CLASS_E_NOAGGREGATION、装置が
//!   答えない IID は E_NOINTERFACE で、どれも出力先を NULL にする。
//! - 出力先を書く答えの最後のエラーは、成功でも ERROR_SXS_KEY_NOT_FOUND (クラスを探す途中の名残)。
//!   quartz.dll のクラスは 0。CLSCTX_LOCAL_SERVER だけの文脈は ERROR_INVALID_PARAMETER。
//! - WebBrowser の部品 (guest/webmake.golden) は、ゲストの中で動く C (guest/crt/sakeweb.c) が作る。部品のサーバは CoUninitialize で
//!   降ろされず、その後の最後のエラーはクラスを載せていないときと同じ。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, KeepError, Operation, Step};
use sake_winapi::word::Word;

use crate::cases::Ole32Case;
use crate::classobj::calls::{REGDB_E_CLASSNOTREG, refuse_proxy, refused, returned, take};
use crate::classobj::{self, Instance, Wanted};
use crate::guid::Clsid;
use crate::out::give_pointer;
use crate::guid::calls::{S_OK, read_guid};
use crate::registry::{Done, Errand, Registry};
use crate::request::{Request, Told};

pub mod class;
#[cfg(test)]
mod tests;

use class::{Asked, Class, QuartzClass, Refusal, refusal};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// CLASS_E_NOAGGREGATION: 集約できないクラス。
pub const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;

/// クラスの集約の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregation {
    /// CLASS_E_NOAGGREGATION で断る。
    Refused,
    /// 外側を見ずに、集約しない物を作る。
    Ignored,
    /// 測っていない。
    Unmeasured,
}

/// sake の中の作り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    /// WMI の場所を探す物 (WbemLocator)。
    Locator,
    /// タスクバーの一覧。
    Taskbar,
    /// 葉の DLL のクラス。
    Leaf(Clsid),
}

/// ゲストの中で動く部品の、物を作る関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// guest/crt/sakeweb.c の `CreateWebBrowser(iid, out)`。
    Browser,
    /// guest/crt/quartz.c の `CreateObject(kind, iid, out)`。
    Quartz(QuartzClass),
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 登録したクラスのオブジェクトで作っている。
    Registered(classobj::Next),
    /// 作り手が答えた。
    Made {
        /// 出力先。
        out: WordOut,
    },
    /// WebBrowser を作る前の最後のエラーを置いた。
    Browser(Instance),
    /// 部品の関数の番地が分かった。これらの引数で呼ぶ。
    Loaded(Vec<u32>),
    /// 部品の関数が答えた。
    Finished,
}

/// 一手。
type Flow = Step<Errand, Next>;

/// クラスのオブジェクトの一手 `flow` を、CoCreateInstance の一手にする。
fn registered(flow: classobj::calls::Flow) -> Flow {
    match flow {
        Step::Done(answer) => Step::Done(answer),
        Step::Ask(ask, next) => Step::Ask(Errand::Plain(ask), Next::Registered(next)),
    }
}

/// 出力先に `object` を書いて `answer` を返す。
fn conclude(state: &mut Registry<'_>, out: WordOut, object: u32, answer: Answer) -> Result<Flow, Halt> {
    give_pointer(&mut state.guest, out, object)?;
    Ok(Step::Done(answer))
}

/// 本体のクラス `class` を作り始める。
fn own(state: &mut Registry<'_>, class: Class, wanted: Instance) -> Result<Flow, Halt> {
    let iid = read_guid(&mut state.guest, wanted.iid)?;
    let made = Next::Made { out: wanted.out };
    match class {
        // ゲストの中で動く部品 (WebBrowser と quartz) は 32 ビットの DLL なので、x64 のプログラムは読み込めない。
        Class::WebBrowser | Class::Quartz(_) if wanted.out.width() == Word::Wide => Err(refused(Ole32Case::UnmeasuredActivation)),
        Class::WebBrowser => {
            give_pointer(&mut state.guest, wanted.out, 0)?;
            Ok(Step::Ask(Errand::Plain(Request::Error(KeepError(WinError::SXS_KEY_NOT_FOUND.number()))), Next::Browser(wanted)))
        }
        Class::WbemLocator => Ok(Step::Ask(Errand::Make { maker: Maker::Locator, iid }, made)),
        Class::TaskbarList => Ok(Step::Ask(Errand::Make { maker: Maker::Taskbar, iid }, made)),
        // 答えも出力先も最後のエラーも、quartz.dll が書く。
        Class::Quartz(quartz) => Ok(Step::Ask(Errand::Load(Part::Quartz(quartz)), Next::Loaded(vec![quartz.kind(), wanted.iid.get(), wanted.out.at().get()]))),
    }
}

/// クラス `id` を作り始める。`aggregated` は外側のオブジェクトを渡されたか。
fn create(state: &mut Registry<'_>, id: Clsid, context: ValueType, aggregated: bool, wanted: Instance) -> Result<Flow, Halt> {
    if !aggregated {
        give_pointer(&mut state.guest, wanted.out, 0)?;
        if let Some(flow) = take(state, &id, Wanted::Instance(wanted))? {
            return Ok(registered(flow));
        }
        refuse_proxy(state, &id, context)?;
    }
    if let Some(class) = Class::of(&id) {
        // 本体のクラスの集約はどれも測っていない。
        return if aggregated { Err(refused(Ole32Case::UnmeasuredActivation)) } else { own(state, class, wanted) };
    }
    let Some(aggregation) = state.catalog.aggregation(&id) else {
        return if !aggregated && state.classes.table.knows(&id) {
            Ok(Step::Done(Answer::fail(WinError::SXS_KEY_NOT_FOUND, REGDB_E_CLASSNOTREG)))
        } else {
            Err(refused(Ole32Case::UnknownClass))
        };
    };
    if aggregated {
        match aggregation {
            Aggregation::Ignored => {}
            Aggregation::Refused => {
                state.companions.unmeasured();
                return conclude(state, wanted.out, 0, Answer::fail(WinError::SXS_KEY_NOT_FOUND, CLASS_E_NOAGGREGATION));
            }
            Aggregation::Unmeasured => return Err(refused(Ole32Case::UnmeasuredActivation)),
        }
    }
    let iid = read_guid(&mut state.guest, wanted.iid)?;
    Ok(Step::Ask(Errand::Make { maker: Maker::Leaf(id), iid }, Next::Made { out: wanted.out }))
}

/// `CoCreateInstance(クラス, 外側, 文脈, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない引数の組合せ、読めない GUID、作り手の無いクラス、書けない出力先は `Unsupported`
/// - 後: 作る前に決まる拒みはその答えで、出力先があれば NULL を書く。他はクラスの作り手がオブジェクトを作り、IID を答えなければ E_NOINTERFACE と NULL、答えれば S_OK とそのポインタ @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests comgraph::the_default_host_matches_windows) @test(sake::guests webmake::the_default_host_matches_windows)
pub struct CoCreateInstance;

impl Operation for CoCreateInstance {
    type Args = (Va, Va, ValueType, Va, WordOut);
    type State<'a> = Registry<'a>;
    type Ask = Errand;
    type Next = Next;

    fn start(mut state: Self::State<'_>, (clsid, outer, context, iid, out): Self::Args) -> Result<Flow, Halt> {
        let state = &mut state;
        let asked = Asked { initialized: state.com.initialized(state.thread), null_out: out.at().get() == 0, context: context.0, aggregated: outer.get() != 0 };
        let refusal = refusal(asked).map_err(refused)?;
        let first = state.com.first_activation();
        match refusal {
            Some(refusal @ Refusal::NullOut) => Ok(Step::Done(Answer::new(refusal.answer()))),
            Some(refusal @ Refusal::NotInitialized) => {
                let answer = refusal.answer();
                conclude(state, out, 0, if first { Answer::fail(WinError::SUCCESS, answer) } else { Answer::new(answer) })
            }
            Some(refusal @ Refusal::NotRegistered(error)) => {
                if class::Context::of(context.0) == Some(class::Context::LocalServer) {
                    let id = read_guid(&mut state.guest, clsid)?;
                    refuse_proxy(state, &id, context)?;
                }
                // クラスを探すまでに載せる DLL は測っていない。
                state.companions.unmeasured();
                conclude(state, out, 0, Answer::fail(error, refusal.answer()))
            }
            None | Some(Refusal::NoAggregation) => {
                let id = read_guid(&mut state.guest, clsid)?;
                create(state, id, context, asked.aggregated, Instance { iid, out })
            }
        }
    }

    fn resume(mut state: Self::State<'_>, next: Next, done: Done) -> Result<Flow, Halt> {
        match (next, done) {
            (Next::Registered(next), Done::Plain(told)) => returned(&mut state, next, told).map(registered),
            (Next::Made { out }, Done::Made(made)) => {
                let answer = if made.is_some() { S_OK } else { E_NOINTERFACE };
                conclude(&mut state, out, made.absent(Absent::Declined, 0), Answer::fail(WinError::SXS_KEY_NOT_FOUND, answer))
            }
            (Next::Browser(Instance { iid, out }), Done::Plain(Told::Kept)) => Ok(Step::Ask(Errand::Load(Part::Browser), Next::Loaded(vec![iid.get(), out.at().get()]))),
            (Next::Loaded(args), Done::Loaded(target)) => {
                let args = args.into_iter().map(Argument::Value).collect();
                Ok(Step::Ask(Errand::Plain(Request::Call(Invoke { target, args })), Next::Finished))
            }
            (Next::Finished, Done::Plain(Told::Returned(returned))) => Ok(Step::Done(Answer::new(returned.value))),
            (Next::Registered(_) | Next::Made { .. } | Next::Browser(_) | Next::Loaded(_) | Next::Finished, _) => {
                Err(Halt::Broken(Broken::State("CoCreateInstance の続きに、別の頼みの済み方が届いた")))
            }
        }
    }
}
