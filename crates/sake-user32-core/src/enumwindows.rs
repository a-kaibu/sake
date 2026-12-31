//! ウィンドウの列挙 (EnumWindows・EnumThreadWindows・EnumChildWindows)。呼び返しは頼みで呼び、残りの並びは続きに持つ。
//!
//! Windows 実機 (guest/krkrmisc.golden・guest/wintree.golden) で測った規則:
//! - 呼び返しを (ウィンドウ、データ) で、新しく作ったウィンドウから順 (Z 順) に呼ぶ。
//! - 呼び返しが 0 を返せばそこで止めて FALSE、全て呼べば呼び返しの答え。どちらも最後のエラーは変えない。
//! - 見えるウィンドウがあれば、`EnumThreadWindows` と同じ Z 順 (808、guest/wizlist.ja-golden)。
//! - 壊したウィンドウは来ない。sake のプロセスの外のウィンドウは無いので、このプロセスのウィンドウだけを数える。
//!
//! `EnumThreadWindows` を Windows 実機 (808、guest/wizlong.ja-golden、見える組のあるスレッドと guest/enumthread.golden) で測った規則:
//! - そのスレッドの最上位のウィンドウを Z 順に渡し、一番後ろに、IME のためにシステムがスレッドごとに作る隠れた止まったウィンドウを渡す。
//!   隠れた持ち主は、持たれるフォームのすぐ後ろにある。
//! - ウィンドウの無いスレッドは呼ばずに TRUE。無い番号と終わったスレッドと、ウィンドウもメッセージの列も持たないスレッドは
//!   ERROR_INVALID_PARAMETER を立てて TRUE。他は最後のエラーを変えない。

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Step};
use sake_winapi::word::FALSE;

use crate::ancestry::listed;
use crate::cases::User32Case;
use crate::stray::Handles;
use crate::window::{DESKTOP, Life};
use crate::windows::Windows;

pub use self::calls::{Children, EnumChildWindows, EnumThreadWindows, EnumWindows, Listing, Opening, TopLevel};

mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 列挙の見るウィンドウの状態。
pub trait Catalog: Handles {
    /// ウィンドウ。
    fn windows(&self) -> &Windows;
    /// 引き継いだコンボボックスの開く一覧があるか。
    fn has_list(&self) -> bool;
    /// `hwnd` が開く一覧のクラスのウィンドウか。
    fn is_list_window(&self, hwnd: Hwnd) -> bool;
    /// 列挙が渡す最上位のウィンドウの並び (前から)。
    fn listing(&self) -> Vec<Hwnd>;
    /// スレッド `thread` の列挙の終わりに来る IME のウィンドウ (次に来るものが最初)。
    ///
    /// # Errors
    /// ハンドルが尽きた。
    fn ime_listed(&mut self, thread: ThreadId, japanese: bool) -> Result<Vec<Hwnd>, Halt>;
    /// スレッド `thread` にメッセージの列があるか。
    fn queued(&self, thread: ThreadId) -> bool;
}

/// 列挙の借りる状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub catalog: &'a mut dyn Catalog,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 日本語版の画面か。
    pub japanese: bool,
}

/// 列挙の関数の外への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnumAsk {
    /// 番号のスレッド。
    Thread(u32),
    /// 呼び返し `target` を (ウィンドウ、データ) で呼ぶ。
    Call {
        /// 呼び返し。
        target: Va,
        /// ウィンドウ。
        hwnd: Hwnd,
        /// データ。
        data: u32,
    },
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnumReply {
    /// 番号のスレッド。無ければ `None`。
    Thread(Option<ThreadId>),
    /// 呼び返しの戻り値。
    Returned(u32),
}

impl Ask for EnumAsk {
    type Reply = EnumReply;
}

/// 途中の列挙。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 呼び返し。
    proc: u32,
    /// データ。
    data: u32,
    /// まだ呼んでいないウィンドウ (次に呼ぶものが最後)。
    rest: Vec<Hwnd>,
    /// 残りの後ろに Z 順を測っていないウィンドウがあるか。
    beyond: bool,
}

/// 列挙の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// スレッドを尋ねた。
    Thread {
        /// 呼び返し。
        proc: u32,
        /// データ。
        data: u32,
    },
    /// 呼び返しを呼んだ。
    Calling(Walk),
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 続きの形の食い違い。
const fn broken() -> Halt {
    Halt::Broken(Broken::State("列挙の頼みと違う答え"))
}

/// 残りのうち次のまだ在るウィンドウで呼び返しを呼び、無ければ `answer`。呼び返しが壊したウィンドウは飛ばす。
fn advance(view: &View<'_>, mut walk: Walk, answer: u32) -> Result<Step<EnumAsk, Next>, Halt> {
    while let Some(hwnd) = walk.rest.pop() {
        if !view.catalog.windows().contains_key(&hwnd) && !view.catalog.ime_window(hwnd) {
            continue;
        }
        let ask = EnumAsk::Call { target: Va::new(walk.proc), hwnd, data: walk.data };
        return Ok(Step::Ask(ask, Next::Calling(walk)));
    }
    if walk.beyond {
        Err(refused(User32Case::EnumUnmeasuredOrder))
    } else {
        Ok(Step::Done(Answer::new(answer)))
    }
}

/// 呼び返しが戻った後: 0 なら列挙を終えて FALSE、他は次のウィンドウへ。
fn returned(view: &View<'_>, next: Next, reply: EnumReply) -> Result<Step<EnumAsk, Next>, Halt> {
    let (Next::Calling(walk), EnumReply::Returned(result)) = (next, reply) else { return Err(broken()) };
    if result == 0 {
        return Ok(Step::Done(Answer::new(FALSE)));
    }
    advance(view, walk, result)
}

/// ウィンドウ `hwnd` が最上位のウィンドウの並びに現れるか。開く一覧のクラスと、作成か破棄の途中で並びに現れるものは扱わない。
fn listed_top(catalog: &dyn Catalog, hwnd: Hwnd) -> Result<bool, Halt> {
    let window = catalog.windows().get(&hwnd).ok_or(Halt::Broken(Broken::State("重なりの順のウィンドウが無い")))?;
    if catalog.is_list_window(hwnd) {
        return Err(refused(User32Case::ComboListWindow));
    }
    if !listed(window.family) {
        return Ok(false);
    }
    if window.life != Life::Alive {
        return Err(refused(User32Case::EnumWithDyingWindow));
    }
    Ok(true)
}

/// 引き継いだコンボボックスの開く一覧があれば扱わない。
fn refuse_lists(catalog: &dyn Catalog) -> Result<(), Halt> {
    if catalog.has_list() { Err(refused(User32Case::ComboListWindow)) } else { Ok(()) }
}

/// 最上位のウィンドウの列挙が渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 最上位のウィンドウだけ (`EnumWindows` と、親が NULL の `EnumChildWindows`)。
    Tops,
    /// 最上位のウィンドウごとに、その後にその子孫も (親がデスクトップの `EnumChildWindows`)。
    Descendants,
}

/// EnumChildWindows の親 `parent` が最上位のウィンドウの列挙になるなら、その範囲。
///
/// # 契約
/// - 後: NULL は最上位のウィンドウだけ、デスクトップはその子孫も、他は `None` @kani(user_child_enum_reach)
#[must_use]
pub const fn top_reach(parent: u32) -> Option<Reach> {
    match parent {
        0 => Some(Reach::Tops),
        DESKTOP => Some(Reach::Descendants),
        _ => None,
    }
}

/// 最上位のウィンドウの列挙の並び (次に呼ぶものが最後) と、その後ろに Z 順を測っていないウィンドウがあるか。
fn every(view: &mut View<'_>, reach: Reach) -> Result<(Vec<Hwnd>, bool), Halt> {
    refuse_lists(view.catalog)?;
    // ハンドルは作った順に大きくなるので、小さい順に並べて後ろから取ると新しい順。
    let hwnds: Vec<Hwnd> = view.catalog.windows().keys().copied().collect();
    let mut rest = Vec::with_capacity(hwnds.len());
    let (mut visible, mut owner, mut shared) = (false, None, false);
    for hwnd in hwnds {
        if !listed_top(view.catalog, hwnd)? {
            continue;
        }
        let Some(window) = view.catalog.windows().get(&hwnd) else { continue };
        let (seen, thread) = (window.visible(), window.thread);
        if seen && reach == Reach::Descendants {
            return Err(refused(User32Case::EnumWithVisible));
        }
        visible |= seen;
        shared |= owner.is_some_and(|other| other != thread);
        owner = Some(thread);
        rest.push(hwnd);
    }
    if visible {
        let mut found: Vec<Hwnd> = view.catalog.listing().into_iter().filter(|hwnd| rest.contains(hwnd)).collect();
        if let (false, Some(thread)) = (shared, owner) {
            found.extend(view.catalog.ime_listed(thread, view.japanese)?);
        }
        found.reverse();
        rest = found;
    }
    if reach == Reach::Descendants {
        let windows = view.catalog.windows();
        let mut order: Vec<Hwnd> = rest.iter().rev().flat_map(|top| core::iter::once(*top).chain(windows.descendants(*top))).collect();
        order.reverse();
        rest = order;
    }
    Ok((rest, visible && shared))
}

