//! 作れるクラス・起動の文脈・断る条件。

use sake::win::cases::Ole32Case;
use sake::win::companions::Deed;
use sake::win::error::WinError;
use sake::win::leaf::{self, Aggregation};
use sake_ole32_core::guid::classes::CLSID_WEB_BROWSER;
use sake::win::ole32::com::{CLASS_E_NOAGGREGATION, guid};
use super::{CO_E_NOTINITIALIZED, E_INVALIDARG, REGDB_E_CLASSNOTREG};

/// 本体がサーバのクラス。葉の DLL がサーバのもの ([`leaf::Class`]) は、実行に入れた葉の DLL の一覧から探す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// CLSID_WebBrowser (ProgID Shell.Explorer) {8856F961-340A-11D0-A96B-00C04FD705A2}。
    WebBrowser,
    /// CLSID_WbemLocator {4590F811-1D3A-11D0-891F-00AA004B2E24}。
    WbemLocator,
    /// CLSID_TaskbarList {56FDF344-FD6D-11D0-958A-006097C9A090}。
    TaskbarList,
    /// quartz.dll のクラス。
    Quartz(QuartzClass),
}

/// ゲストの中で動く quartz.dll (guest/crt/quartz.c) が作るクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuartzClass {
    /// CLSID_FilterGraph {E436EBB3-524F-11CE-9F53-0020AF0BA770}。
    FilterGraph,
    /// CLSID_MemoryAllocator {1E651CC0-B199-11D0-8212-00C04FC32C45}。
    MemoryAllocator,
}

impl QuartzClass {
    /// CreateObject の `kind`。
    ///
    /// # 契約
    /// - 後: フィルタグラフは 0、標本の入れ物は 1 (guest/crt/quartz.c の CreateObject が分ける値) @test(sake::guests japan::dsalloc::the_japanese_host_matches_windows) @kani(ole32_class_rules)
    pub(super) const fn kind(self) -> u32 {
        match self {
            QuartzClass::FilterGraph => 0,
            QuartzClass::MemoryAllocator => 1,
        }
    }
}

/// CLSID_WbemLocator の 16 バイト (Data1・Data2・Data3 は小さい桁から)。
pub(super) const CLSID_WBEM_LOCATOR: [u8; 16] = guid(0x4590F811_1D3A_11D0_891F_00AA004B2E24);

/// CLSID_FilterGraph の 16 バイト。
pub(super) const CLSID_FILTER_GRAPH: [u8; 16] = [0xB3, 0xEB, 0x36, 0xE4, 0x4F, 0x52, 0xCE, 0x11, 0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70];

/// CLSID_TaskbarList の 16 バイト。
pub(super) const CLSID_TASKBAR_LIST: [u8; 16] = [0x44, 0xF3, 0xFD, 0x56, 0x6D, 0xFD, 0xD0, 0x11, 0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90];

/// CLSID_MemoryAllocator の 16 バイト。
pub(super) const CLSID_MEMORY_ALLOCATOR: [u8; 16] = [0xC0, 0x1C, 0x65, 0x1E, 0x99, 0xB1, 0xD0, 0x11, 0x82, 0x12, 0x00, 0xC0, 0x4F, 0xC3, 0x2C, 0x45];

impl Class {
    /// CLSID のクラス。
    ///
    /// # 契約
    /// - 拒む: 表に無い CLSID は `None`
    /// - 後: 表の CLSID ならそのクラス @test(sake::guests comdsound::the_default_host_matches_windows)
    pub(super) const fn of(clsid: &[u8; 16]) -> Option<Class> {
        match *clsid {
            CLSID_WEB_BROWSER => Some(Class::WebBrowser),
            CLSID_WBEM_LOCATOR => Some(Class::WbemLocator),
            CLSID_FILTER_GRAPH => Some(Class::Quartz(QuartzClass::FilterGraph)),
            CLSID_MEMORY_ALLOCATOR => Some(Class::Quartz(QuartzClass::MemoryAllocator)),
            CLSID_TASKBAR_LIST => Some(Class::TaskbarList),
            _ => None,
        }
    }

    /// サーバの DLL を載せる動作。
    ///
    /// # 契約
    /// - 後: WbemLocator は [`Deed::WmiLocator`]、フィルタグラフは [`Deed::GraphClass`]、標本の入れ物は [`Deed::Unmeasured`]、WebBrowser とタスクバーの一覧は (載る DLL を測っていないので) [`Deed::Unmeasured`] @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests commods::the_default_host_matches_windows) @test(sake::guests wmimods::the_default_host_matches_windows)
    pub(super) const fn deed(self) -> Deed {
        match self {
            Class::Quartz(QuartzClass::FilterGraph) => Deed::GraphClass,
            // 標本の入れ物だけか、WebBrowser の部品か、タスクバーの一覧を作ったときに読み込まれる DLL は測っていない。
            Class::Quartz(QuartzClass::MemoryAllocator) | Class::WebBrowser | Class::TaskbarList => Deed::Unmeasured,
            Class::WbemLocator => Deed::WmiLocator,
        }
    }
}

/// CLSID の指すクラス。
#[derive(Clone, Copy, Debug)]
pub(super) enum Found {
    /// 本体のクラス。
    Own(Class),
    /// 葉の DLL のクラス。
    Leaf(&'static leaf::Class),
}

impl Found {
    /// サーバの DLL を載せる動作。
    pub(super) const fn deed(self) -> Deed {
        match self {
            Found::Own(class) => class.deed(),
            Found::Leaf(class) => class.deed,
        }
    }

    /// 外側のオブジェクトを渡したとき (集約) の扱い。本体のクラスはどれも測っていない。
    pub(super) const fn aggregation(self) -> Aggregation {
        match self {
            Found::Own(_) => Aggregation::Unmeasured,
            Found::Leaf(class) => class.aggregation,
        }
    }
}

/// CLSCTX の、測った値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Context {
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
    pub(crate) const fn of(word: u32) -> Option<Context> {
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
pub(super) enum Refusal {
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
    pub(super) const fn answer(self) -> u32 {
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
pub(super) const fn refusal(initialized: bool, null_out: bool, context: u32, aggregated: bool) -> Result<Option<Refusal>, Ole32Case> {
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
