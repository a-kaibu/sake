//! アプリが足した駆動部 (acmDriverAddA/W の ACM_DRIVERADDF_FUNCTION)。
//!
//! 駆動部は呼び手の手続き (DRIVERPROC) で、管理は全ての仕事を知らせとして頼む。決まりは Windows 実機 (guest/acmuser.golden) で測った。
//! 並びは、このプロセスだけの駆動部 (新しい順)、Windows に入っている駆動部、全てのプロセスの駆動部の順。全てのプロセスの駆動部が
//! 二つあれば、並びを確かめる関数 ([`refresh`]) のたびに入れ替わり、全ての駆動部へ知らせが届く。
//! 手順は [`manage`] と [`flow`]、手順を進めるのは [`run`]。

mod flow;
mod heads;
mod manage;
pub mod run;
mod script;

use sake_ordered::BTreeMap;

use super::Msacm32;
use super::driver::{INVALFLAG, INVALHANDLE, INVALPARAM, NODRIVER, NOTPOSSIBLE, Object, Place, SUPPORT_CODEC, load, put};
use super::format::TAG_PCM;
use super::needs::Text;
use super::stream::{Buffers, OPEN_ASYNC, OpenArgs};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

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
/// acmDriverAdd の旗: 種類の欄と、その中の ACM_DRIVERADDF_NAME・ACM_DRIVERADDF_FUNCTION・ACM_DRIVERADDF_NOTIFYHWND、ACM_DRIVERADDF_GLOBAL。
const ADD_KIND: u32 = 7;
const ADD_NAME: u32 = 1;
const ADD_UNKNOWN: u32 = 2;
const ADD_FUNCTION: u32 = 3;
const ADD_NOTIFY: u32 = 4;
const ADD_GLOBAL: u32 = 8;
/// 駆動部を使っている間に外した答え (MMSYSERR_ALLOCATED)。
const ALLOCATED: u32 = 4;
/// 一つのプロセスが足せる、全てのプロセスの駆動部の数。
const MOST_GLOBALS: usize = 2;
/// MMSYSERR_ERROR。
const ERROR: u32 = 1;
/// 元の種類を PCM に決めて勧めを聞く旗 (ACM_FORMATSUGGESTF_WFORMATTAG)。
const SUGGEST_TAG: u32 = 0x0001_0000;

/// 駆動部の扱う形式の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tag {
    /// dwFormatTag。
    tag: u32,
    /// cbFormatSize。
    size: u32,
}

/// 足した駆動部。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// 知らせの受け手。
    whom: Whom,
    /// 全てのプロセスの駆動部か (偽ならこのプロセスだけ)。
    global: bool,
    /// fdwSupport。
    support: u32,
    /// 形式の種類。番号の順。
    tags: Vec<Tag>,
}

/// 開いた、足した駆動部。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenOwn {
    /// 足した順の番号。
    serial: u32,
    /// dwDriverId が DRV_OPEN の答えの受け手。
    whom: Whom,
}

/// 足した駆動部で開いた流れ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnFlow {
    /// 開いた流れ。
    begun: Begun,
    /// 用意した頭の番地から、そのときの番地と大きさへ。
    prepared: BTreeMap<u32, Buffers>,
}

impl OwnFlow {
    /// 頭の無い流れ。
    ///
    /// # 契約
    /// - 後: 用意した頭が無い @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Begun) -> OwnFlow)]
    const fn new(begun: Begun) -> OwnFlow {
        OwnFlow { begun, prepared: BTreeMap::new() }
    }
}

impl Added {
    /// 形式 `tag` を扱うか。
    ///
    /// # 契約
    /// - 後: 足したときに答えた種類のどれかなら真 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    fn handles(&self, tag: u32) -> bool {
        self.tags.iter().any(|known| known.tag == tag)
    }

    /// 種類 `tag` (決めなければどれでも) の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: その種類を扱わなければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 手続きの答えた語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Option<u32>) -> Option<u32>)]
    fn size(&self, tag: Option<u32>) -> Option<u32> {
        self.tags.iter().filter_map(|known| tag.is_none_or(|tag| known.tag == tag).then_some(known.size)).max()
    }
}

/// 番号 `serial` の駆動部の HACMDRIVERID。
///
/// # 契約
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: Windows に入っている駆動部の後ろの番号のハンドル @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (数えるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
fn id(serial: u32) -> Option<u32> {
    Object::Driver.handle(Place::count().checked_add(serial)?)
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

impl Msacm32 {
    /// 全てのプロセスの駆動部か (`global`)、このプロセスだけの駆動部。
    ///
    /// # 契約
    /// - 後: 並びの順。このプロセスだけの駆動部は新しいものが先 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の鍵を返すだけ)
    #[flux_rs::spec(fn(&Self, bool) -> Vec<(u32, &Added)>)]
    fn roster(&self, global: bool) -> Vec<(u32, &Added)> {
        let mut found = Vec::new();
        if global {
            for serial in &self.globals {
                if let Some(added) = self.added.get(serial) {
                    found.push((*serial, added));
                }
            }
            return found;
        }
        for (serial, added) in self.added.iter().rev() {
            if !added.global {
                found.push((*serial, added));
            }
        }
        found
    }

    /// 足した駆動部 `added` を、番号 `serial` で並びに入れる。
    ///
    /// # 契約
    /// - 後: 全てのプロセスの駆動部なら、その並びの終わりに入る @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の鍵にするだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Added))]
    fn enlist(&mut self, serial: u32, added: Added) {
        if added.global {
            self.globals.push(serial);
        }
        self.added.insert(serial, added);
    }

    /// 番号 `serial` の駆動部を並びから除く。
    ///
    /// # 契約
    /// - 後: 表と並びのどちらにも無い @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の鍵を除くだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn dismiss(&mut self, serial: u32) {
        self.added.remove(&serial);
        self.globals.retain(|kept| *kept != serial);
    }

    /// プロセスの終わりに片付けの知らせを送る駆動部が残っているか。
    ///
    /// # 契約
    /// - 後: 足して外していない駆動部があれば真 @test(sake::guests acmuser::the_default_host_matches_windows)
    pub(in crate::win) const fn keeps_drivers(&self) -> bool {
        !self.added.is_empty()
    }

    /// 足した駆動部の HACMDRIVERID と fdwSupport。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の鍵を返すだけ)
    #[flux_rs::spec(fn(&Self, bool) -> Vec<(u32, u32)>)]
    pub(super) fn own_ids(&self, global: bool) -> Vec<(u32, u32)> {
        self.roster(global).into_iter().filter_map(|(serial, added)| id(serial).map(|id| (id, added.support))).collect()
    }

    /// 足した駆動部の HACMDRIVERID `handle` の番号。
    ///
    /// # 契約
    /// - 拒む: 足していないか、外したなら `None`
    /// - 後: 足した順の番号 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    fn own_listed(&self, handle: u32) -> Option<u32> {
        let serial = Object::Driver.ordinal(handle)?.checked_sub(Place::count())?;
        self.added.contains_key(&serial).then_some(serial)
    }

    /// HACMDRIVERID か HACMDRIVER か HACMSTREAM `object` の後ろの、足した駆動部の番号。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 足した順の番号 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    fn own_behind(&self, object: u32) -> Option<u32> {
        let open = self.opened_own.get(&object).map(|open| open.serial);
        let flow = self.flows.get(&object).map(|flow| flow.begun.serial);
        self.own_listed(object).or(open).or(flow)
    }

    /// `object` の後ろの、足した駆動部の HACMDRIVERID。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 足したときに渡した HACMDRIVERID @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn own_id(&self, object: u32) -> Option<u32> {
        id(self.own_behind(object)?)
    }

    /// 説明を聞ける HACMDRIVERID か HACMDRIVER `handle` の、足した駆動部。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 表の駆動部 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Added>)]
    fn own_named(&self, handle: u32) -> Option<&Added> {
        let open = self.opened_own.get(&handle).map(|open| open.serial);
        self.added.get(&self.own_listed(handle).or(open)?)
    }

    /// acmMetrics の相手 `object` の、足した駆動部の説明。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: このプロセスだけの駆動部の順位は 0、全てのプロセスの駆動部は Windows の駆動部の後ろの順位 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Facts>)]
    pub(super) fn own_facts(&self, object: u32) -> Option<Facts> {
        let serial = self.own_behind(object)?;
        let added = self.added.get(&serial)?;
        let mut priority = 0;
        if added.global {
            priority = Place::count();
            for other in &self.globals {
                priority = priority.saturating_add(1);
                if *other == serial {
                    break;
                }
            }
        }
        Some(Facts { support: added.support, largest: added.size(None).unwrap_or_default(), priority })
    }

    /// 足した駆動部だけの、種類 `tag` の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: 扱う駆動部が無ければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Option<u32>) -> Option<u32>)]
    pub(super) fn own_largest(&self, tag: Option<u32>) -> Option<u32> {
        self.added.values().filter_map(|added| added.size(tag)).max()
    }

    /// 全ての駆動部から種類 `tag` を探すときに説明を聞く駆動部。
    ///
    /// # 契約
    /// - 後: 並びの中で終わりの、その種類を扱う駆動部 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Pick)]
    fn describer(&self, tag: u32) -> Pick {
        let last = |global: bool| self.roster(global).into_iter().rev().find(|(_, added)| added.handles(tag)).map(|(_, added)| added.whom);
        if let Some(whom) = last(true) {
            return Pick::Own(whom);
        }
        if Place::handled(tag) {
            return Pick::Other;
        }
        last(false).map_or(Pick::Other, Pick::Own)
    }

    /// 全ての駆動部から、種類 `tag` (0 ならどれでも) の最も大きい形式を答える駆動部。
    ///
    /// # 契約
    /// - 後: 並びの中で初めの、最も大きい形式の駆動部 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Pick)]
    fn largest_describer(&self, tag: u32) -> Pick {
        let asked = (tag != 0).then_some(tag);
        let (mut pick, mut most) = (Pick::Other, None);
        for (_, added) in self.roster(false) {
            let size = added.size(asked);
            if size > most {
                (pick, most) = (Pick::Own(added.whom), size);
            }
        }
        let built_in = Place::largest(asked);
        if built_in > most {
            (pick, most) = (Pick::Other, built_in);
        }
        for (_, added) in self.roster(true) {
            let size = added.size(asked);
            if size > most {
                (pick, most) = (Pick::Own(added.whom), size);
            }
        }
        pick
    }

    /// 元 `from` と先 `to` の両方を扱う駆動部。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, bool, u32, Option<u32>) -> Vec<(u32, Whom)>)]
    fn both(&self, global: bool, from: u32, to: Option<u32>) -> Vec<(u32, Whom)> {
        let mut found = Vec::new();
        for (serial, added) in self.roster(global) {
            if added.handles(from) && to.is_none_or(|to| added.handles(to)) {
                found.push((serial, added.whom));
            }
        }
        found
    }

    /// 種類 `tag` の形式を `kind` (ACMDRIVERDETAILS_SUPPORTF_CODEC か CONVERTER) で変換するという駆動部。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と旗はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, bool, u32, u32) -> Vec<Candidate>)]
    fn openers(&self, global: bool, tag: u32, kind: u32) -> Vec<Candidate> {
        let mut found = Vec::new();
        for (serial, added) in self.roster(global) {
            if added.support & kind != 0 && added.handles(tag) {
                found.push(Candidate::Own { serial, whom: added.whom });
            }
        }
        found
    }

    /// 次に開く駆動部の HACMDRIVER。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: まだ渡していないハンドル @test(sake::guests acmuser::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (数え上げるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub(super) fn issue_open(&mut self) -> Option<u32> {
        let handle = Object::Open.handle(self.made)?;
        self.made = self.made.saturating_add(1);
        Some(handle)
    }
}

/// 駆動部を足す。
///
/// # 契約
/// - 拒む: 三つ目の全てのプロセスの駆動部は `CrowdedGlobals`。名前で足すこと、ウィンドウへの知らせ、決まりの無い種類の 2 は `UnmeasuredAdd`。書けない出力先と尽きたハンドルは `Unsupported`
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも他を変えない)。他は出力先を NULL に、最後のエラーを 0 にし、NULL の名前は MMSYSERR_NODRIVER、NULL のウィンドウは MMSYSERR_INVALHANDLE、手続きか HINSTANCE が NULL か順位が 0 でなければ MMSYSERR_INVALPARAM、同じ手続きを既に足していれば MMSYSERR_ERROR、他は [`manage::add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (out, instance, param, priority, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags & !(ADD_KIND | ADD_GLOBAL) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    put(ctx, api, out, 0, 0)?;
    load(ctx)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    match (flags & ADD_KIND, param) {
        (ADD_FUNCTION, 1..) if instance != 0 && priority == 0 => {}
        (ADD_NAME, 0) => return Ok(Reply::Return(NODRIVER)),
        (ADD_NOTIFY, 0) => return Ok(Reply::Return(INVALHANDLE)),
        (ADD_NAME | ADD_NOTIFY | ADD_UNKNOWN, _) => return Err(unsupported(api, Msacm32Case::UnmeasuredAdd)),
        _ => return Ok(Reply::Return(INVALPARAM)),
    }
    let global = flags & ADD_GLOBAL != 0;
    let state = ctx.dll();
    if state.added.values().any(|added| added.whom.procedure == param && added.global == global) {
        return Ok(Reply::Return(ERROR));
    }
    if global && state.globals.len() >= MOST_GLOBALS {
        return Err(unsupported(api, Msacm32Case::CrowdedGlobals));
    }
    let serial = state.adds;
    let others = state.everyone();
    let module = Object::Module.handle(serial).ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
    ctx.dll_mut().adds = serial.saturating_add(1);
    let whom = Whom { procedure: param, module, owner: instance, instance: 0 };
    start(ctx, api, Operation::Add { serial, whom, global, others, out })
}

impl Msacm32 {
    /// 足した全ての駆動部の受け手。
    ///
    /// # 契約
    /// - 後: 並びの順 @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Vec<Whom>)]
    fn everyone(&self) -> Vec<Whom> {
        self.roster(false).into_iter().chain(self.roster(true)).map(|(_, added)| added.whom).collect()
    }
}

/// 並びを確かめる。確かめた後の `then` を続ける。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 全てのプロセスの駆動部が二つなければ `None` で何も変えない。あれば二つを入れ替え、最後のエラーを 0 にして、全ての駆動部へ並びの順に ACMDM_DRIVER_NOTIFY を送った後の `then` の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Refreshed) -> Result<Option<Reply>, End>)]
pub(super) fn refresh(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, then: Refreshed) -> Result<Option<Reply>, End> {
    let state = ctx.dll_mut();
    if state.globals.len() < MOST_GLOBALS {
        return Ok(None);
    }
    state.globals.reverse();
    let everyone = state.everyone();
    start(ctx, api, Operation::Refresh { everyone, then }).map(Some)
}

/// 終了コード `code` で終わるプロセスの、残った駆動部を片付ける。片付けた後は DLL への `next` 番目の知らせから続ける。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 並びの順に DRV_CLOSE・DRV_DISABLE・DRV_FREE を送り (全てのプロセスの駆動部は、二つあればどちらにも送らない)、駆動部の無いプロセスとして終わりを続ける @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 番号と終了コードはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Reply, End>)]
pub(in crate::win) fn leave(ctx: &mut Ctx<'_, '_, Msacm32>, next: u32, code: u32) -> Result<Reply, End> {
    let state = ctx.dll();
    let globals = if state.globals.len() < MOST_GLOBALS { state.roster(true) } else { Vec::new() };
    let everyone = state.roster(false).into_iter().chain(globals).map(|(_, added)| added.whom).collect();
    start(ctx, "ExitProcess", Operation::Leave { everyone, next, code })
}

/// acmDriverAddA。手続きで足す駆動部には文字列の引数が無い。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_add_a(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    add(ctx, "acmDriverAddA", args)
}

/// acmDriverAddW。手続きで足す駆動部には文字列の引数が無い。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_add_w(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    add(ctx, "acmDriverAddW", args)
}

/// acmDriverRemove。
///
/// # 契約
/// - 拒む: Windows に入っている駆動部を外すことは `RemovedBuiltIn`、全てのプロセスの駆動部が二つあるときにそれを外すことは `CrowdedGlobals`、0 と 1 でない旗は `UnmeasuredRemove`
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE、開いたままなら最後のエラーを 0 にして MMSYSERR_ALLOCATED、他は [`manage::remove`] の後で MMSYSERR_NOERROR。全てのプロセスの駆動部を外せば他の駆動部へ知らせる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32)) -> Result<Reply, End>)]
fn acm_driver_remove(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmDriverRemove";
    if Place::listed(handle).is_some() {
        return Err(unsupported(API, Msacm32Case::RemovedBuiltIn));
    }
    let state = ctx.dll();
    let found = state.own_listed(handle).and_then(|serial| state.added.get(&serial).map(|added| (serial, added.whom, added.global)));
    let Some((serial, whom, global)) = found else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags > 1 {
        return Err(unsupported(API, Msacm32Case::UnmeasuredRemove));
    }
    let used = state.opened_own.values().any(|open| open.serial == serial) || state.flows.values().any(|flow| flow.begun.serial == serial);
    let others = global.then(|| state.everyone().into_iter().filter(|other| *other != whom).collect());
    let crowded = global && state.globals.len() >= MOST_GLOBALS;
    ctx.set_last_error(WinError::SUCCESS)?;
    if used {
        return Ok(Reply::Return(ALLOCATED));
    }
    if crowded {
        return Err(unsupported(API, Msacm32Case::CrowdedGlobals));
    }
    start(ctx, API, Operation::Remove { serial, whom, others })
}

/// acmDriverOpen の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部でなければ `None`、他は [`manage::open`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32) -> Result<Option<Reply>, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, id: u32, out: u32) -> Result<Option<Reply>, End> {
    let state = ctx.dll();
    let found = state.own_listed(id).and_then(|serial| state.added.get(&serial).map(|added| (serial, added.whom)));
    let Some((serial, whom)) = found else { return Ok(None) };
    start(ctx, api, Operation::Open { serial, whom, out }).map(Some)
}

/// acmDriverClose の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の HACMDRIVER でなければ `None`、0 でない旗は MMSYSERR_INVALFLAG、他は DRV_CLOSE を送って閉じる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32) -> Result<Option<Reply>, End>)]
pub(super) fn close(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, handle: u32, flags: u32) -> Result<Option<Reply>, End> {
    let Some(open) = ctx.dll().opened_own.get(&handle).copied() else { return Ok(None) };
    if flags != 0 {
        return Ok(Some(Reply::Return(INVALFLAG)));
    }
    start(ctx, api, Operation::Close { handle, whom: open.whom }).map(Some)
}

/// acmDriverDetailsA/W の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: 読めない `out` は `Unsupported`。[`start`] の拒むもの
/// - 後: 足した駆動部でなければ `None`、0 でない旗は MMSYSERR_INVALFLAG、四バイトに満たない cbStruct は MMSYSERR_INVALPARAM、他は駆動部に聞いた説明 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (u32, u32, u32), Text) -> Result<Option<Reply>, End>)]
pub(super) fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (id, out, flags): (u32, u32, u32), kind: Text) -> Result<Option<Reply>, End> {
    let Some((whom, local)) = ctx.dll().own_named(id).map(|added| (added.whom, added.support & LOCAL)) else { return Ok(None) };
    if flags != 0 {
        return Ok(Some(Reply::Return(INVALFLAG)));
    }
    let Some(size) = super::details::room(ctx, api, out, kind)? else { return Ok(Some(Reply::Return(INVALPARAM))) };
    start(ctx, api, Operation::Details { whom, local, out, size, kind }).map(Some)
}

/// acmFormatTagDetailsA/W の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部が答えないなら `None`、他は ACMDM_FORMATTAG_DETAILS の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 引数はどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (u32, u32, u32), (u32, u32), Text) -> Result<Option<Reply>, End>)]
pub(super) fn describe_tag(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (handle, out, flags): (u32, u32, u32), (index, tag): (u32, u32), kind: Text) -> Result<Option<Reply>, End> {
    const LARGEST: u32 = 2;
    let state = ctx.dll();
    let pick = if handle != 0 {
        state.own_opened(handle).map_or(Pick::Other, Pick::Own)
    } else if flags == LARGEST {
        state.largest_describer(tag)
    } else {
        state.describer(tag)
    };
    let Pick::Own(whom) = pick else { return Ok(None) };
    start(ctx, api, Operation::Tag { whom, index, tag, flags, out, kind }).map(Some)
}

impl Msacm32 {
    /// 開いた HACMDRIVER `handle` の、足した駆動部の、足したときの受け手。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部を開いたハンドルでなければ `None`
    /// - 後: 形式の種類の説明は、開いたときでなく足したときの dwDriverId で聞く @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Whom>)]
    fn own_opened(&self, handle: u32) -> Option<Whom> {
        let serial = self.opened_own.get(&handle)?.serial;
        self.added.get(&serial).map(|added| added.whom)
    }
}

/// 元の形式の WAVEFORMATEX のバイト数。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 種類の番号と、PCM は 16、他は cbSize を足したバイト数 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<(u32, u32), End>)]
fn shape(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32) -> Result<(u32, u32), End> {
    let tag = short(ctx, api, at)?;
    if tag == u32::from(TAG_PCM) {
        return Ok((tag, 16));
    }
    Ok((tag, short(ctx, api, at.wrapping_add(16))?.saturating_add(18)))
}

/// acmFormatSuggest の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Asked {
    /// HACMDRIVER。
    pub(super) handle: u32,
    /// 元の形式。
    pub(super) from: u32,
    /// 写す先とバイト数。
    pub(super) to: u32,
    pub(super) room: u32,
    /// fdwSuggest。
    pub(super) flags: u32,
}

/// acmFormatSuggest の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 読めない形式は `Unsupported`。[`start`] の拒むもの
/// - 後: 開いた駆動部を決めず、扱う足した駆動部も無ければ `None`。開いた駆動部の扱わない種類を求めれば ACMERR_NOTPOSSIBLE、種類を決めずに最も大きい形式に足りない写す先は MMSYSERR_INVALPARAM (最後のエラーは変えない)、他は [`manage::suggest`] の答え。PCM の元の種類を決めない問いは PCM を求めるものとして始める @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Asked) -> Result<Option<Reply>, End>)]
pub(super) fn suggest(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, asked: Asked) -> Result<Option<Reply>, End> {
    let Asked { handle, from, to, room, flags } = asked;
    if ctx.dll().added.is_empty() {
        return Ok(None);
    }
    let (source, given) = shape(ctx, api, from)?;
    let wished = if flags & SUGGEST_TAG == 0 { None } else { Some(short(ctx, api, to)?) };
    if handle != 0 {
        let Some(whom) = ctx.dll().own_opened(handle) else { return Ok(None) };
        let open = ctx.dll().opened_own.get(&handle).map_or(whom, |open| open.whom);
        let Some(size) = ctx.dll().own_named(handle).and_then(|added| added.size(wished)) else { return Ok(Some(Reply::Return(NOTPOSSIBLE))) };
        if wished.is_none() && room < size {
            return Ok(Some(Reply::Return(INVALPARAM)));
        }
        let sizer = wished.map(|tag| (whom, tag));
        let asked = Suggestion { from, given, to, room, flags, sizer, before: vec![open], built_in: None, after: Vec::new(), searching: false, implied: false };
        return start(ctx, api, Operation::Suggest(asked)).map(Some);
    }
    let implied = wished.is_none() && source == u32::from(TAG_PCM);
    let (wished, flags) = if implied { (Some(source), flags | SUGGEST_TAG) } else { (wished, flags) };
    let state = ctx.dll();
    let whoms = |global: bool| -> Vec<Whom> { state.both(global, source, wished).into_iter().map(|(_, whom)| whom).collect() };
    let (before, after) = (whoms(false), whoms(true));
    if before.is_empty() && after.is_empty() {
        return Ok(None);
    }
    let sizer = wished.and_then(|tag| match state.describer(tag) {
        Pick::Own(whom) => Some((whom, tag)),
        Pick::Other => None,
    });
    if wished.is_none() && room < Place::largest(None).max(state.own_largest(None)).unwrap_or_default() {
        return Ok(Some(Reply::Return(INVALPARAM)));
    }
    let built_in = super::suggest::built_in(ctx, api, Asked { handle, from, to, room, flags }, source, wished)?;
    let asked = Suggestion { from, given, to, room, flags, sizer, before, built_in, after, searching: true, implied };
    start(ctx, api, Operation::Suggest(asked)).map(Some)
}

/// 番地 `at` の 16 ビットの欄 (形式の種類の番号か cbSize)。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 小さい端の順の値 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<u32, End>)]
pub(super) fn short(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32) -> Result<u32, End> {
    let bytes: [u8; 2] = abi::read_value(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    Ok(u32::from(u16::from_le_bytes(bytes)))
}

/// acmStreamOpen の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 足した駆動部へのフィルターは `OwnFilter`、尽きた HACMSTREAM、読めない形式は `Unsupported`。[`start`] の拒むもの
/// - 後: 足した駆動部が関わらなければ `None`。開いた駆動部を決めた非同期の流れと、その駆動部のしない仕事 (同じ種類どうしの変換器か、違う種類の圧縮器) は ACMERR_NOTPOSSIBLE、他は [`flow::begin`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, OpenArgs) -> Result<Option<Reply>, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, args: OpenArgs) -> Result<Option<Reply>, End> {
    let opened = ctx.dll().opened_own.get(&args.driver).copied();
    if opened.is_none() && (args.driver != 0 || args.filter != 0 || args.flags & OPEN_ASYNC != 0 || ctx.dll().added.is_empty()) {
        return Ok(None);
    }
    if args.filter != 0 {
        return Err(unsupported(api, Msacm32Case::OwnFilter));
    }
    if args.flags & OPEN_ASYNC != 0 {
        return Ok(Some(Reply::Return(NOTPOSSIBLE)));
    }
    let (source, given) = shape(ctx, api, args.from)?;
    let (target, room) = shape(ctx, api, args.to)?;
    // 同じ種類どうしは変換器、違えば圧縮器の仕事で、駆動部は PCM でない側の種類で探す。
    let kind = if source == target { SUPPORT_CONVERTER } else { SUPPORT_CODEC };
    let tag = if source == u32::from(TAG_PCM) { target } else { source };
    let state = ctx.dll();
    let (mut candidates, after) = (state.openers(false, tag, kind), state.openers(true, tag, kind));
    if let Some(open) = opened
        && state.added.get(&open.serial).is_none_or(|added| added.support & kind == 0)
    {
        return Ok(Some(Reply::Return(NOTPOSSIBLE)));
    }
    if opened.is_none() {
        if candidates.is_empty() && after.is_empty() {
            return Ok(None);
        }
        load(ctx)?;
        if super::stream::converts(ctx, args)? {
            candidates.push(Candidate::BuiltIn);
        }
        candidates.extend(after);
    }
    let handle = ctx.dll_mut().issue_stream().ok_or(unsupported(api, Msacm32Case::StreamsRunOut))?;
    // PCM の形式の後ろの cbSize は 0。
    let second = given.max(18).next_multiple_of(4);
    let mut formats = read_format(ctx, api, args.from, given)?;
    formats.resize(host_len(second), 0);
    formats.extend(read_format(ctx, api, args.to, room)?);
    let size = second.saturating_add(room).saturating_add(4);
    formats.resize(host_len(size), 0);
    let opened = opened.map(|open| (open.serial, open.whom));
    let asked = Beginning { tag, kind, formats, second, size, callback: args.callback, instance: args.instance, flags: args.flags, handle, opened, candidates };
    start(ctx, api, Operation::Begin { asked, args }).map(Some)
}

/// 形式の `size` バイト。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: ゲストのメモリのバイト @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn read_format(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32, size: u32) -> Result<Vec<u8>, End> {
    abi::read_vec(ctx.process(), ctx.env(), Va::new(at), host_len(size)).or_unsupported(api, Msacm32Case::UnreadableArgs)
}
