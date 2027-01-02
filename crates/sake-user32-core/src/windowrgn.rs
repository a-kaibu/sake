//! SetWindowRgn と GetWindowRgn。領域のオブジェクトの読み書きと消去、メッセージの送信は DLL に尋ねる。

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_gdi32_core::regions::complexity;
use sake_gdi32_core::surface::{Area, Region};
use sake_geom::{Point, Size};
use sake_raster::gdi::region::{Mode, combine_scanline};
use sake_save::Save;
use sake_winapi::args::{Bool32, Hrgn, Hwnd};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::invalidate::{Change, change};
use crate::paints::{Paints, local};
use crate::stray::{Strays, missing};
use crate::styles::WS_CLIPCHILDREN;
use crate::window::{Family, Window};
use crate::windows::Windows;

mod cases;
mod plan;

pub use cases::RegionCase;
pub use plan::{Before, Plan, plan};

/// ウィンドウの表の外の状態。
pub trait Kinds {
    /// `hwnd` がゲストのクラスのウィンドウか。
    fn plain(&self, hwnd: Hwnd) -> bool;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a mut Windows,
    /// 更新の領域。
    pub paints: &'a mut Paints,
    /// ウィンドウの表に無いハンドル。
    pub strays: Strays<'a>,
    /// ウィンドウの種類。
    pub kinds: &'a dyn Kinds,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 領域を替えたウィンドウに行うこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reshape {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 子なら親。
    pub parent: Option<Hwnd>,
    /// WM_WINDOWPOSCHANGING の旗。
    pub asked: u32,
    /// WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗。
    pub placed: u32,
    /// 親を消去するか。
    pub erase_parent: bool,
    /// WM_NCPAINT の領域 (画面の座標)。空なら WM_NCPAINT と WM_ERASEBKGND を送らない。
    pub frame: Region,
    /// 引き取って消す領域のオブジェクト (0 は無い)。
    pub taken: u32,
    /// 関数の後の最後のエラーを ERROR_INVALID_HANDLE にするか (子に領域を置くと 6 になる)。
    pub leaves_error: bool,
}

/// DLL への頼み。
#[derive(Debug)]
pub enum RegionAsk {
    /// 領域のオブジェクト `0` の矩形を尋ねる (領域でなければ `None`)。
    Areas(u32),
    /// 領域のオブジェクト `to` を `region` にする (領域でなければ `None`)。
    Copy {
        /// 領域のハンドル。
        to: u32,
        /// 写す領域。
        region: Region,
    },
    /// 領域を替えたことを画面へ伝えて、メッセージを送り、関数を TRUE で終える。
    Apply(Box<Reshape>),
}

impl Ask for RegionAsk {
    /// [`RegionAsk::Areas`] は矩形、[`RegionAsk::Copy`] は写せば空でない `Some`。
    type Reply = Option<Vec<Area>>;
}

/// 尋ねた後に残ること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Rest {
    /// 領域を置く。
    Set {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 渡された領域のオブジェクト。
        region: u32,
        /// 描き直すか。
        redraw: bool,
    },
    /// 写した領域の種類を返す。
    Got {
        /// 種類。
        kind: u32,
    },
    /// DLL が関数を終える。
    Applied,
}

type Next = Result<Step<RegionAsk, Rest>, Halt>;

fn refused(case: RegionCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 無いウィンドウなら失敗の答え、呼んだスレッドのウィンドウなら `None`。
fn absent(view: &View<'_>, hwnd: Hwnd) -> Result<Option<Answer>, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, 0).map(Some);
    }
    view.windows.owned_by_thread(hwnd, view.thread).map_err(|case| Halt::Refused(Case::from(case)))?;
    Ok(None)
}

/// 領域を置けると測った形のウィンドウ: ゲストのクラスの、クライアントの外の無いウィンドウ。子は、子を切り抜く親のただ一つの見える子。
/// 最上位で描き直すものは、見える子が無い。
fn check(view: &View<'_>, hwnd: Hwnd, window: &Window, redraw: bool) -> Result<(), RegionCase> {
    if !view.kinds.plain(hwnd) {
        return Err(RegionCase::RegionOnSystemWindow);
    }
    if window.window != window.client() {
        return Err(RegionCase::RegionWithFrame);
    }
    let visible = |child: &Hwnd| view.windows.get(child).is_some_and(Window::visible);
    match window.family {
        Family::Child { parent, .. } => {
            let outer = view.windows.get(&parent).ok_or(RegionCase::RegionOnChild)?;
            let alone = outer.children.iter().all(|child| *child == hwnd || !visible(child));
            let seen = view.windows.shown(hwnd);
            if outer.style & WS_CLIPCHILDREN == 0 || !alone || !seen || window.children.iter().any(visible) {
                return Err(RegionCase::RegionOnChild);
            }
        }
        Family::Top | Family::Owned { .. } => {
            if redraw && view.windows.shown(hwnd) && window.children.iter().any(visible) {
                return Err(RegionCase::RegionWithChildren);
            }
        }
    }
    Ok(())
}

/// 領域を `new` にして、描き直す所を覚える。
fn apply(view: View<'_>, hwnd: Hwnd, taken: u32, redraw: bool, new: Option<Region>) -> Next {
    let window = view.windows.get(&hwnd).ok_or(Halt::Broken(Broken::State("ウィンドウが無い")))?;
    check(&view, hwnd, window, redraw).map_err(refused)?;
    let Size { width, height } = window.window.size();
    let at = window.window;
    let parent = match window.family {
        Family::Child { parent, .. } => Some(parent),
        Family::Top | Family::Owned { .. } => None,
    };
    let before = Before {
        size: Size { width: i64::from(width), height: i64::from(height) },
        old: view.windows.shape(hwnd).cloned(),
        new: new.clone(),
        redraw,
        shown: view.windows.shown(hwnd),
        child: parent.is_some(),
    };
    let planned = plan(&before).map_err(refused)?;
    let leaves_error = parent.is_some() && new.is_some();
    view.windows.set_shape(hwnd, new);
    let add = Change::Add { erase: true };
    let broken = Halt::Broken;
    if let Some(parent) = parent.filter(|_| !planned.parent.is_empty()) {
        let outer = view.windows.get(&parent).ok_or(broken(Broken::State("親が無い")))?.client();
        let spot = local(at, Point { x: outer.left, y: outer.top });
        let areas = planned.parent.offset(Point { x: spot.left, y: spot.top });
        change(view.windows, view.paints, parent, areas.areas(), add).map_err(broken)?;
    }
    if !planned.update.is_empty() {
        change(view.windows, view.paints, hwnd, planned.update.areas(), add).map_err(broken)?;
    }
    let frame = planned.frame.offset(Point { x: i64::from(at.left), y: i64::from(at.top) });
    let reshape = Reshape { hwnd, parent, asked: planned.asked, placed: planned.placed, erase_parent: !planned.parent.is_empty(), frame, taken, leaves_error };
    Ok(Step::Ask(RegionAsk::Apply(Box::new(reshape)), Rest::Applied))
}

/// `SetWindowRgn(ウィンドウ, 領域, 描き直すか)`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウと、[`check`] と [`plan`] の拒む形は止まる
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。領域でないハンドルは 0。他は領域を置き、渡された領域を引き取って TRUE @test(sake::guests windowrgn::the_default_host_matches_windows)
pub struct SetWindowRgn;

impl Operation for SetWindowRgn {
    type Args = (Hwnd, Hrgn, Bool32);
    type State<'a> = View<'a>;
    type Ask = RegionAsk;
    type Next = Rest;

    fn start(view: View<'_>, (hwnd, region, redraw): (Hwnd, Hrgn, Bool32)) -> Next {
        if let Some(answer) = absent(&view, hwnd)? {
            return Ok(Step::Done(answer));
        }
        let redraw = redraw.0 != 0;
        if region.0 != 0 {
            return Ok(Step::Ask(RegionAsk::Areas(region.0), Rest::Set { hwnd, region: region.0, redraw }));
        }
        apply(view, hwnd, 0, redraw, None)
    }

    fn resume(view: View<'_>, rest: Rest, areas: Option<Vec<Area>>) -> Next {
        match rest {
            Rest::Set { hwnd, region, redraw } => {
                let Some(areas) = areas else { return Ok(Step::Done(Answer::new(0))) };
                apply(view, hwnd, region, redraw, Some(combine_scanline(&areas, &[], Mode::Or)))
            }
            Rest::Got { .. } | Rest::Applied => Err(Halt::Broken(Broken::State("SetWindowRgn の続きが違う"))),
        }
    }
}

/// `GetWindowRgn(ウィンドウ, 領域)`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウと、領域でないハンドルに写すのは止まる
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で ERROR (0)。領域の無いウィンドウは 0。他は写して種類を返す @test(sake::guests windowrgn::the_default_host_matches_windows)
pub struct GetWindowRgn;

impl Operation for GetWindowRgn {
    type Args = (Hwnd, Hrgn);
    type State<'a> = View<'a>;
    type Ask = RegionAsk;
    type Next = Rest;

    fn start(view: View<'_>, (hwnd, to): (Hwnd, Hrgn)) -> Next {
        if let Some(answer) = absent(&view, hwnd)? {
            return Ok(Step::Done(answer));
        }
        let Some(region) = view.windows.shape(hwnd).cloned() else { return Ok(Step::Done(Answer::new(0))) };
        let kind = complexity(&region);
        Ok(Step::Ask(RegionAsk::Copy { to: to.0, region }, Rest::Got { kind }))
    }

    fn resume(_: View<'_>, rest: Rest, copied: Option<Vec<Area>>) -> Next {
        let Rest::Got { kind } = rest else { return Err(Halt::Broken(Broken::State("GetWindowRgn の続きが違う"))) };
        if copied.is_none() {
            return Err(refused(RegionCase::RegionNotARegion));
        }
        Ok(Step::Done(Answer::new(kind)))
    }
}

