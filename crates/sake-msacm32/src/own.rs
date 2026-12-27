//! アプリが足した駆動部 (acmDriverAddA/W の ACM_DRIVERADDF_FUNCTION)。
//!
//! 駆動部は呼び手の手続き (DRIVERPROC) で、管理は全ての仕事を知らせとして頼む。決まりは Windows 実機 (guest/acmuser.golden) で測った。
//! 並びは、このプロセスだけの駆動部 (新しい順)、Windows に入っている駆動部、全てのプロセスの駆動部の順。全てのプロセスの駆動部が
//! 二つあれば、並びを確かめる関数 ([`refresh`]) のたびに入れ替わり、全ての駆動部へ知らせが届く。
//! 手順は [`manage`] と [`flow`]、手順を進めるのは [`run`]。

mod converting;
pub(super) use self::converting::{Asked, suggest, short, begin};
mod describing;
use self::describing::{shape};
pub(super) use self::describing::{open, close, describe, describe_tag};
mod adding;
use self::adding::{acm_driver_add_a, acm_driver_add_w, acm_driver_remove};
mod registry;
mod flow;
mod heads;
mod manage;
pub mod run;
mod script;

use sake_msacm32_core::host::{Installed, Serial};
use sake_save::Save;
use sake_ordered::BTreeMap;

use super::Msacm32;
use super::driver::Place;
use super::stream::Buffers;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::leaf::Departure;

use self::flow::{Beginning, Begun, Candidate};
pub(super) use self::flow::{FLAGS, GIVEN, KEPT, ROOM};
pub(super) use self::heads::{convert, end, prepare, size, unprepare};
use self::manage::{SUPPORT_CONVERTER, Suggestion};
pub(super) use self::run::Refreshed;
use self::run::{Operation, start};
use self::script::Whom;

#[cfg(kani)]
mod proofs;

/// 駆動部を足す関数と外す関数。
pub static APIS: [Api; 3] = [
    api!(Msacm32, "acmDriverAddA", acm_driver_add_a, loads Unmeasured),
    api!(Msacm32, "acmDriverAddW", acm_driver_add_w, loads Unmeasured),
    api!(Msacm32, "acmDriverRemove", acm_driver_remove),
];

/// ACMDRIVERDETAILS_SUPPORTF_LOCAL。
const LOCAL: u32 = 0x4000_0000;
/// ACM_DRIVERADDF_GLOBAL。
const ADD_GLOBAL: u32 = 8;
const ADD_NAME: u32 = 1;
const ADD_UNKNOWN: u32 = 2;
const ADD_FUNCTION: u32 = 3;
const ADD_NOTIFY: u32 = 4;
/// 駆動部を使っている間に外した答え (MMSYSERR_ALLOCATED)。
const ALLOCATED: u32 = 4;
/// 一つのプロセスが足せる、全てのプロセスの駆動部の数。
const MOST_GLOBALS: usize = 2;
/// MMSYSERR_ERROR。
const ERROR: u32 = 1;
/// 元の種類を PCM に決めて勧めを聞く旗 (ACM_FORMATSUGGESTF_WFORMATTAG)。
const SUGGEST_TAG: u32 = 0x0001_0000;

/// 駆動部の扱う形式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Tag {
    /// dwFormatTag。
    #[save(1)]
    tag: u32,
    /// cbFormatSize。
    #[save(2)]
    size: u32,
}

/// 足した駆動部。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Added {
    /// 知らせの受け手。
    #[save(1)]
    whom: Whom,
    /// 全てのプロセスの駆動部か (偽ならこのプロセスだけ)。
    #[save(2)]
    global: bool,
    /// fdwSupport。
    #[save(3)]
    support: u32,
    /// 形式の種類。番号の順。
    #[save(4)]
    tags: Vec<Tag>,
}

/// 開いた、足した駆動部。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OpenOwn {
    /// 足した順の番号。
    #[save(1)]
    serial: u32,
    /// dwDriverId が DRV_OPEN の答えの受け手。
    #[save(2)]
    whom: Whom,
}

/// 足した駆動部で開いた流れ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct OwnFlow {
    /// 開いた流れ。
    #[save(1)]
    begun: Begun,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    #[save(2)]
    prepared: BTreeMap<u32, Buffers>,
}

impl OwnFlow {
    /// 頭の無い流れ。
    ///
    /// # 契約
    /// - 後: 用意した頭が無い @test(sake::guests acmuser::the_default_host_matches_windows)
    const fn new(begun: Begun) -> OwnFlow {
        OwnFlow { begun, prepared: BTreeMap::new() }
    }
}

impl Added {
    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 足したときに答えた種類のどれかなら真 @test(sake::guests acmuser::the_default_host_matches_windows)
    fn handles(&self, tag: u32) -> bool {
        self.tags.iter().any(|known| known.tag == tag)
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmuser::the_default_host_matches_windows)
    fn size(&self, tag: Option<u32>) -> Option<u32> {
        self.tags.iter().filter_map(|known| tag.is_none_or(|tag| known.tag == tag).then_some(known.size)).max()
    }
}

/// 番号 `serial` の駆動部の HACMDRIVERID。
///
/// # 契約
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: Windows に入っている駆動部の後ろの番号のハンドル @test(sake::guests acmuser::the_default_host_matches_windows)
fn id(serial: u32) -> Option<u32> {
    Installed(Place::count()).id(Serial(serial))
}

/// 種類の説明を答える駆動部。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    /// 足した駆動部。
    Own(Whom),
    /// Windows に入っている駆動部か、無い。
    Other,
}

/// ハンドルの後ろの、足した駆動部の説明。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Facts {
    /// fdwSupport。
    pub(super) support: u32,
    /// 形式の最も大きいバイト数。
    pub(super) largest: u32,
    /// 優先の順位。
    pub(super) priority: u32,
}

/// 並びを確かめる。確かめた後の `then` を続ける。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 全てのプロセスの駆動部が二つなければ `None` で何も変えない。あれば二つを入れ替え、最後のエラーを 0 にして、全ての駆動部へ並びの順に ACMDM_DRIVER_NOTIFY を送った後の `then` の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Refreshed) -> Result<Option<Reply>, End>)]
pub(super) fn refresh(ctx: &mut Ctx<'_, '_, Msacm32>, then: Refreshed) -> Result<Option<Reply>, End> {
    let state = ctx.dll_mut();
    if state.globals.len() < MOST_GLOBALS {
        return Ok(None);
    }
    state.globals.reverse();
    let everyone = state.everyone();
    start(ctx, Operation::Refresh { everyone, then }).map(Some)
}

/// 終わるプロセスの、残った駆動部を片付ける。片付けた後は `departure` を続ける。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 並びの順に DRV_CLOSE・DRV_DISABLE・DRV_FREE を送り (全てのプロセスの駆動部は、二つあればどちらにも送らない)、駆動部の無いプロセスとして終わりを続ける @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Departure) -> Result<Reply, End>)]
pub(crate) fn leave(ctx: &mut Ctx<'_, '_, Msacm32>, departure: Departure) -> Result<Reply, End> {
    let state = ctx.dll();
    let globals = if state.globals.len() < MOST_GLOBALS { state.roster(true) } else { Vec::new() };
    let everyone = state.roster(false).into_iter().chain(globals).map(|(_, added)| added.whom).collect();
    start(ctx, Operation::Leave { everyone, departure })
}
