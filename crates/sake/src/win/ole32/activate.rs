//! クラスのオブジェクトの作成 (ole32 の `CoCreateInstance`)。
//!
//! sake が作れるクラスは [`Class::of`] の表に並び、作り手は [`super::needs`] が持ち主の DLL から借りる。Windows に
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

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{ComObject, Flags, Number, ValueType};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Ole32Case;
use crate::win::companions::Deed;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;
use crate::win::ole32::clsid::CLSID_WEB_BROWSER;
use crate::win::ole32::com::{S_OK, com_out, guid};

#[cfg(kani)]
mod proofs;

/// クラスのオブジェクトの作成の関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CoCreateInstance", co_create_instance),
    api!(Ole32, "CoSetProxyBlanket", co_set_proxy_blanket),
];

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// REGDB_E_CLASSNOTREG。
const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
/// CLASS_E_NOAGGREGATION。
const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// sake が作れるクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Class {
    /// CLSID_DirectSound {47D4D946-62E8-11CF-93BC-444553540000}。
    DirectSound,
    /// CLSID_DirectSound8 {3901CC3F-84B5-4FA4-BA35-AA8172B8A09B}。
    DirectSound8,
    /// CLSID_WebBrowser (ProgID Shell.Explorer) {8856F961-340A-11D0-A96B-00C04FD705A2}。
    WebBrowser,
    /// CLSID_WbemLocator {4590F811-1D3A-11D0-891F-00AA004B2E24}。
    WbemLocator,
    /// CLSID_MMDeviceEnumerator {BCDE0395-E52F-467C-8E3D-C4579291692E}。
    MMDeviceEnumerator,
    /// CLSID_TaskbarList {56FDF344-FD6D-11D0-958A-006097C9A090}。
    TaskbarList,
    /// quartz.dll のクラス。
    Quartz(QuartzClass),
    /// CLSID_WICImagingFactory1 {CACAF262-9370-4615-A13B-9F5539DA4C0A} と CLSID_WICImagingFactory2 {317D06E8-5F24-433D-BDF7-79CE68D8ABC2}。
    ImagingFactory,
}

/// ゲストの中で動く quartz.dll (guest/crt/quartz.c) が作るクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum QuartzClass {
    /// CLSID_FilterGraph {E436EBB3-524F-11CE-9F53-0020AF0BA770}。
    FilterGraph,
    /// CLSID_MemoryAllocator {1E651CC0-B199-11D0-8212-00C04FC32C45}。
    MemoryAllocator,
}

impl QuartzClass {
    /// CreateObject の `kind`。
    ///
    /// # 契約
    /// - 後: フィルタグラフは 0、標本の入れ物は 1 (guest/crt/quartz.c の CreateObject が分ける値) @test(sake::guests directshow::dsalloc_matches_japanese_windows) @kani(ole32_class_rules)
    ///
    /// 篩型で絞らない: どのクラスでも (二つだけの列挙)
    const fn kind(self) -> u32 {
        match self {
            QuartzClass::FilterGraph => 0,
            QuartzClass::MemoryAllocator => 1,
        }
    }
}

/// CLSID_DirectSound の 16 バイト (Data1・Data2・Data3 は小さい桁から)。
const CLSID_DIRECT_SOUND: [u8; 16] = [0x46, 0xD9, 0xD4, 0x47, 0xE8, 0x62, 0xCF, 0x11, 0x93, 0xBC, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00];
/// CLSID_DirectSound8 の 16 バイト。
const CLSID_DIRECT_SOUND8: [u8; 16] = [0x3F, 0xCC, 0x01, 0x39, 0xB5, 0x84, 0xA4, 0x4F, 0xBA, 0x35, 0xAA, 0x81, 0x72, 0xB8, 0xA0, 0x9B];
/// CLSID_WbemLocator の 16 バイト。
const CLSID_WBEM_LOCATOR: [u8; 16] = guid(0x4590_F811, 0x1D3A, 0x11D0, [0x89, 0x1F, 0x00, 0xAA, 0x00, 0x4B, 0x2E, 0x24]);
/// CLSID_MMDeviceEnumerator の 16 バイト。
const CLSID_MM_DEVICE_ENUMERATOR: [u8; 16] = guid(0xBCDE_0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
/// CLSID_FilterGraph の 16 バイト。
const CLSID_FILTER_GRAPH: [u8; 16] = [0xB3, 0xEB, 0x36, 0xE4, 0x4F, 0x52, 0xCE, 0x11, 0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70];
/// CLSID_TaskbarList の 16 バイト。
const CLSID_TASKBAR_LIST: [u8; 16] = [0x44, 0xF3, 0xFD, 0x56, 0x6D, 0xFD, 0xD0, 0x11, 0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90];
/// CLSID_MemoryAllocator の 16 バイト。
const CLSID_MEMORY_ALLOCATOR: [u8; 16] = [0xC0, 0x1C, 0x65, 0x1E, 0x99, 0xB1, 0xD0, 0x11, 0x82, 0x12, 0x00, 0xC0, 0x4F, 0xC3, 0x2C, 0x45];
/// CLSID_WICImagingFactory1 の 16 バイト。
const CLSID_IMAGING_FACTORY1: [u8; 16] = [0x62, 0xF2, 0xCA, 0xCA, 0x70, 0x93, 0x15, 0x46, 0xA1, 0x3B, 0x9F, 0x55, 0x39, 0xDA, 0x4C, 0x0A];
/// CLSID_WICImagingFactory2 の 16 バイト。
const CLSID_IMAGING_FACTORY2: [u8; 16] = [0xE8, 0x06, 0x7D, 0x31, 0x24, 0x5F, 0x3D, 0x43, 0xBD, 0xF7, 0x79, 0xCE, 0x68, 0xD8, 0xAB, 0xC2];

impl Class {
    /// CLSID のクラス。
    ///
    /// # 契約
    /// - 拒む: 表に無い CLSID は `None`
    /// - 後: 表の CLSID ならそのクラス @test(sake::guests comdsound::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: CLSID はどのバイト列でも (表を引くだけ)
    const fn of(clsid: &[u8; 16]) -> Option<Class> {
        match *clsid {
            CLSID_DIRECT_SOUND => Some(Class::DirectSound),
            CLSID_DIRECT_SOUND8 => Some(Class::DirectSound8),
            CLSID_WEB_BROWSER => Some(Class::WebBrowser),
            CLSID_WBEM_LOCATOR => Some(Class::WbemLocator),
            CLSID_MM_DEVICE_ENUMERATOR => Some(Class::MMDeviceEnumerator),
            CLSID_FILTER_GRAPH => Some(Class::Quartz(QuartzClass::FilterGraph)),
            CLSID_MEMORY_ALLOCATOR => Some(Class::Quartz(QuartzClass::MemoryAllocator)),
            CLSID_IMAGING_FACTORY1 | CLSID_IMAGING_FACTORY2 => Some(Class::ImagingFactory),
            CLSID_TASKBAR_LIST => Some(Class::TaskbarList),
            _ => None,
        }
    }

    /// サーバの DLL を載せる動作。
    ///
    /// # 契約
    /// - 後: WbemLocator は [`Deed::WmiLocator`]、MMDeviceEnumerator は [`Deed::SoundEnumerator`]、DirectSound と DirectSound8 は [`Deed::SoundClass`]、フィルタグラフは [`Deed::GraphClass`]、標本の入れ物は [`Deed::Unmeasured`]、WIC の工場は [`Deed::ImagingClass`]、WebBrowser とタスクバーの一覧は (載る DLL を測っていないので) [`Deed::Unmeasured`] @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests commods::the_default_host_matches_windows) @test(sake::guests wmimods::the_default_host_matches_windows)
    const fn deed(self) -> Deed {
        match self {
            Class::DirectSound | Class::DirectSound8 => Deed::SoundClass,
            Class::Quartz(QuartzClass::FilterGraph) => Deed::GraphClass,
            // 標本の入れ物だけか、WebBrowser の部品か、タスクバーの一覧を作ったときに読み込まれる DLL は測っていない。
            Class::Quartz(QuartzClass::MemoryAllocator) | Class::WebBrowser | Class::TaskbarList => Deed::Unmeasured,
            Class::ImagingFactory => Deed::ImagingClass,
            Class::WbemLocator => Deed::WmiLocator,
            Class::MMDeviceEnumerator => Deed::SoundEnumerator,
        }
    }

    /// 外側のオブジェクトを渡したとき (集約) の扱い。
    ///
    /// # 契約
    /// - 後: DirectSound は断り、WIC の工場は外側を見ずに普通の物を作る。他は測っていない @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows) @kani(ole32_class_rules)
    const fn aggregation(self) -> Aggregation {
        match self {
            Class::DirectSound | Class::DirectSound8 => Aggregation::Refused,
            Class::Quartz(_) | Class::TaskbarList | Class::WbemLocator | Class::MMDeviceEnumerator | Class::WebBrowser => Aggregation::Unmeasured,
            Class::ImagingFactory => Aggregation::Ignored,
        }
    }
}

/// クラスの集約の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aggregation {
    /// CLASS_E_NOAGGREGATION で断る。
    Refused,
    /// 外側を見ずに、集約しない物を作る。
    Ignored,
    /// 測っていない。
    Unmeasured,
}

/// CLSCTX の、測った値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Context {
    /// CLSCTX_INPROC_SERVER を含む (1、CLSCTX_LOCAL_SERVER と合わせた 5、CLSCTX_ALL の 0x17)。
    InProcess,
    /// CLSCTX_LOCAL_SERVER だけ (4)。
    LocalServer,
    /// どちらのサーバも含まない (0 と CLSCTX_INPROC_HANDLER の 2)。
    NoServer,
}

impl Context {
    /// CLSCTX の語の文脈。
    ///
    /// # 契約
    /// - 拒む: 測っていない語は `None`
    /// - 後: 1・5・0x17 は `InProcess`、4 は `LocalServer`、0 と 2 は `NoServer` @kani(ole32_activation)
    ///
    /// 篩型で絞らない: 文脈はどの値でも (表を引くだけ)
    const fn of(word: u32) -> Option<Context> {
        match word {
            1 | 5 | 0x17 => Some(Context::InProcess),
            4 => Some(Context::LocalServer),
            0 | 2 => Some(Context::NoServer),
            _ => None,
        }
    }
}

/// オブジェクトを作る前に決まる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    /// 出力先が NULL。
    NullOut,
    /// スレッドが COM を初期化していない。
    NotInitialized,
    /// 文脈に合うサーバの登録が無い (最後のエラーは文脈で違う)。
    NotRegistered(WinError),
    /// クラスが集約を受けない。
    NoAggregation,
}

impl Refusal {
    /// 関数の答え。
    ///
    /// # 契約
    /// - 後: 出力先の NULL は E_INVALIDARG、他は CO_E_NOTINITIALIZED・REGDB_E_CLASSNOTREG・CLASS_E_NOAGGREGATION @kani(ole32_activation)
    ///
    /// 篩型で絞らない: 列挙はどの値でも (表を引くだけ)
    const fn answer(self) -> u32 {
        match self {
            Refusal::NullOut => E_INVALIDARG,
            Refusal::NotInitialized => CO_E_NOTINITIALIZED,
            Refusal::NotRegistered(_) => REGDB_E_CLASSNOTREG,
            Refusal::NoAggregation => CLASS_E_NOAGGREGATION,
        }
    }
}

/// 引数から、オブジェクトを作る前に決まる答え (作ってよければ `None`)。
///
/// # 契約
/// - 拒む: 測っていない組合せ (出力先の NULL と他の拒み、サーバの無い文脈と集約) と測っていない文脈は `UnmeasuredActivation`
/// - 後: 初期化していないスレッドは他の引数に関わらず `NotInitialized`。初期化してあれば、出力先の NULL は `NullOut`、サーバの無い文脈は `NotRegistered`、集約は `NoAggregation`、どれでもなければ `None` @kani(ole32_activation)
///
/// 篩型で絞らない: 文脈と真偽はどの値でも (表を引くだけ)
const fn refusal(initialized: bool, null_out: bool, context: u32, aggregated: bool) -> Result<Option<Refusal>, Ole32Case> {
    let Some(context) = Context::of(context) else { return Err(Ole32Case::UnmeasuredActivation) };
    match (initialized, null_out, context, aggregated) {
        (false, false, _, _) => Ok(Some(Refusal::NotInitialized)),
        (true, true, Context::InProcess, false) => Ok(Some(Refusal::NullOut)),
        (true, false, Context::LocalServer, false) => Ok(Some(Refusal::NotRegistered(WinError::INVALID_PARAMETER))),
        (true, false, Context::NoServer, false) => Ok(Some(Refusal::NotRegistered(WinError::SXS_KEY_NOT_FOUND))),
        (true, false, Context::InProcess, true) => Ok(Some(Refusal::NoAggregation)),
        (true, false, Context::InProcess, false) => Ok(None),
        (false | true, true, _, _) | (true, false, Context::LocalServer | Context::NoServer, true) => Err(Ole32Case::UnmeasuredActivation),
    }
}

/// ゲストのメモリの GUID の 16 バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `Unsupported`
/// - 後: `addr` からの 16 バイト @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<[u8; 16], End>)]
pub(super) fn read_guid(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, addr: u32) -> Result<[u8; 16], End> {
    let mut bytes = [0u8; 16];
    match abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut bytes).or_fault()? {
        Ok(()) => Ok(bytes),
        Err(_) => Err(unsupported(api, Ole32Case::UnreadableGuid)),
    }
}

/// WebBrowser の部品を、ゲストの中で動く C (guest/crt/sakeweb.c) に作らせる。
///
/// Windows 実機 (guest/webmake.golden) で測った: 部品のサーバは CoUninitialize で降ろされず、その後の最後のエラーは
/// クラスを載せていないときと同じ。
///
/// # 契約
/// - 拒む: 書けない出力先か、部品の DLL を置けなければ `End`
/// - 後: 出力先を NULL、最後のエラーを ERROR_SXS_KEY_NOT_FOUND にして、`iid` の口を `out` に置く関数を呼ぶ。その答えが CoCreateInstance の答え @test(sake::guests webmake::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
fn web_browser(ctx: &mut Ctx<'_, '_, Ole32>, iid: u32, out: u32) -> Result<Reply, End> {
    com_out(ctx.process(), ctx.env(), "CoCreateInstance", out, &[0; 4])?;
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    ctx.parts().1.deeds.mark(Class::WebBrowser.deed());
    let target = super::needs::web_browser_maker(ctx)?;
    Ok(Reply::Call(Callback { target, args: vec![Arg::Value(iid), Arg::Value(out)], then: Then::Result }))
}

/// クラス `class` のサーバを使ったことを覚える (一緒に読み込まれた DLL)。
///
/// # 契約
/// - 後: クラスを探したことと、`class` のサーバの DLL を載せる動作 ([`Class::deed`]) をしたことになる @test(sake::guests commods::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: どのクラスでも (印を立てるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Class))]
fn served(ctx: &mut Ctx<'_, '_, Ole32>, class: Class) {
    ctx.parts().1.deeds.mark(Deed::ClassSearch);
    ctx.parts().1.deeds.mark(class.deed());
}

/// # 契約
/// - 拒む: 測っていない引数の組合せ、読めない GUID、sake が作り手を持たないクラス、書けない出力先なら `End`
/// - 後: 作る前に決まる拒みはその答えで、出力先があれば NULL を書く。他はクラスの作り手 (quartz.dll のクラスはゲストの中で動くその関数) がオブジェクトを作り、IID を答えなければ E_NOINTERFACE と NULL、答えれば S_OK とそのポインタ @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests comgraph::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va, ValueType, Va, Va)) -> Result<Reply, End>)]
fn co_create_instance(ctx: &mut Ctx<'_, '_, Ole32>, (clsid, outer, context, iid, out): (Va, Va, ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CoCreateInstance";
    let thread = ctx.thread();
    let initialized = ctx.dll().co_init.initialized(thread);
    let refused = refusal(initialized, out.get() == 0, context.0, outer.get() != 0).map_err(|case| unsupported(API, case))?;
    let first = ctx.dll_mut().co_init.first_activation();
    let (answer, object, error) = match refused {
        Some(Refusal::NullOut) => return Ok(Reply::Return(Refusal::NullOut.answer())),
        Some(Refusal::NotInitialized) => (Refusal::NotInitialized.answer(), 0, first.then_some(WinError::SUCCESS)),
        Some(Refusal::NotRegistered(error)) => {
            // クラスを探すまでに載せる DLL は測っていない。
            ctx.parts().1.deeds.mark(Deed::Unmeasured);
            (REGDB_E_CLASSNOTREG, 0, Some(error))
        }
        aggregated @ (None | Some(Refusal::NoAggregation)) => {
            let class = Class::of(&read_guid(ctx, API, clsid.get())?).ok_or(unsupported(API, Ole32Case::UnknownClass))?;
            match (aggregated.map(|_| ()), class.aggregation()) {
                (Some(()), Aggregation::Refused) => {
                    ctx.parts().1.deeds.mark(Deed::Unmeasured);
                    (CLASS_E_NOAGGREGATION, 0, Some(WinError::SXS_KEY_NOT_FOUND))
                }
                (Some(()), Aggregation::Unmeasured) => return Err(unsupported(API, Ole32Case::UnmeasuredActivation)),
                (None, _) | (Some(()), Aggregation::Ignored) => {
                    let wanted = read_guid(ctx, API, iid.get())?;
                    let made = match class {
                        Class::DirectSound => super::needs::make_sound_device(ctx, false, wanted)?,
                        Class::DirectSound8 => super::needs::make_sound_device(ctx, true, wanted)?,
                        Class::WebBrowser => return web_browser(ctx, iid.get(), out.get()),
                        Class::WbemLocator => super::wmi::activate(ctx, API, wanted)?,
                        Class::MMDeviceEnumerator => super::needs::find_sound_endpoints(ctx, API, wanted)?,
                        Class::TaskbarList => super::taskbar::activate(ctx, API, wanted)?,
                        // 答えも出力先も最後のエラーも、quartz.dll が書く。
                        Class::Quartz(quartz) => {
                            let target = super::needs::quartz_export(ctx, "CreateObject")?;
                            served(ctx, class);
                            let args = [quartz.kind(), iid.get(), out.get()].map(Arg::Value).to_vec();
                            return Ok(Reply::Call(Callback { target, args, then: Then::Result }));
                        }
                        Class::ImagingFactory => super::needs::make_imaging_factory(ctx, API, wanted)?,
                    };
                    served(ctx, class);
                    (made.map_or(E_NOINTERFACE, |_| S_OK), made.unwrap_or(0), Some(WinError::SXS_KEY_NOT_FOUND))
                }
            }
        }
    };
    com_out(ctx.process(), ctx.env(), API, out.get(), &object.to_le_bytes())?;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(answer))
}

/// RPC_C_AUTHN_WINNT。
const AUTHENTICATION_NTLM: u32 = 10;
/// RPC_C_AUTHN_LEVEL_CALL と RPC_C_IMP_LEVEL_IMPERSONATE (どちらも 3)。
const LEVEL: u32 = 3;

/// 代理の呼び出しの権利を置く。
///
/// # 契約
/// - 拒む: WMI の接続でない代理、測った引数 (RPC_C_AUTHN_WINNT・0・NULL・3・3・NULL・0) の他なら `End`
/// - 後: S_OK で、最後のエラーは何度目でも ERROR_NO_TOKEN @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Number, Number, Va, Number, Number, Va, Flags)) -> Result<Reply, End>)]
fn co_set_proxy_blanket(ctx: &mut Ctx<'_, '_, Ole32>, (proxy, service, authorization, principal, level, impersonation, identity, capabilities): (ComObject, Number, Number, Va, Number, Number, Va, Flags)) -> Result<Reply, End> {
    let settings = [service.0, authorization.0, principal.get(), level.0, impersonation.0, identity.get(), capabilities.0];
    if settings != [AUTHENTICATION_NTLM, 0, 0, LEVEL, LEVEL, 0, 0] || !super::wmi::is_connection(ctx, proxy.0) {
        return Err(unsupported("CoSetProxyBlanket", Ole32Case::OtherBlanket));
    }
    ctx.set_last_error(WinError::NO_TOKEN)?;
    Ok(Reply::Return(S_OK))
}
