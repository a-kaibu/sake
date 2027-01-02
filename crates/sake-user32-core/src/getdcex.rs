//! GetDCEx (Windows 実機 guest/dcex.golden)。旗の読み方は [`crate::dcex`]。
//!
//! DCX_CACHE の DC を作り、ウィンドウの描ける所に子の所を除く限りと渡した領域の限りを置く。INTERSECTRGN と EXCLUDERGN の領域は
//! 画面の座標で、呼び手の物でなくなる。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_gdi32_core::surface::{Area, Region};
use sake_geom::{Point, Rect};
use sake_save::Save;
use sake_winapi::args::{Flags, Hrgn, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::dcex::{Cut, Read, Wanted, read, shift};
use crate::shapes;
use crate::styles::WS_CLIPCHILDREN;
use crate::window::{Family, Window};
use crate::windowdc::{KeptDcs, screen_window};
use crate::windows::Windows;

/// GetDCEx の状態。
pub struct Cutting<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// クラスの区別。
    pub kept: &'a dyn KeptDcs,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// DC の原点と大きさを決める長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Extent {
    /// クライアント。
    Client,
    /// 枠を含むウィンドウの全体。
    Whole,
}

/// 呼び方の決まったウィンドウと旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Aim {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 渡した領域。
    pub region: Hrgn,
    /// 旗の求め方。
    pub wanted: Wanted,
}

/// DLL への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Cutter {
    /// 画面の DC を作る。
    Screen,
    /// 持ち主のスレッド `owner` が呼んだプロセスのものか確かめる。別のプロセスなら DLL が止める。
    SameProcess {
        /// ウィンドウの持ち主のスレッド。
        owner: ThreadId,
    },
    /// 枠の層を持たせられるか。
    Frame {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// ウィンドウの長方形 (画面の座標)。
        window: Rect<i32>,
    },
    /// 呼び手の領域の中身 (画面の座標)。
    CutRegion {
        /// 領域のハンドル。
        region: Hrgn,
    },
    /// 限り `system` を置いた DC を作って覚える。先に呼び手の領域 `discard` を消す。
    Make {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC の長方形。
        extent: Extent,
        /// 描ける所の限り。限りが無ければ後から変わる子を追う。
        system: Option<Region>,
        /// 呼び手の物でなくなった領域。
        discard: Option<Hrgn>,
    },
}

/// [`Cutter`] の答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Cutted {
    /// 同じプロセス。
    Checked,
    /// 枠の層を持てるか。
    Frame(Layer),
    /// 領域の中身。領域でないハンドルなら `None`。
    Region(Option<Region>),
    /// 渡す DC。
    Dc(u32),
}

/// ウィンドウが枠の層を持てるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// 持たせた。
    Held,
    /// 持てない。
    Refused,
}

impl Ask for Cutter {
    type Reply = Cutted;
}

/// 途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// プロセスの確かめの後、残りを確かめる。
    Checking(Aim),
    /// 枠の層の答えを待つ。
    Layering(Aim),
    /// 領域の中身を待つ。
    Cutting(Aim, Extent),
    /// DC の答えを待つ。
    Making,
}

fn refused() -> Halt {
    Halt::Refused(Case::from(User32Case::DcEx))
}

impl Cutting<'_> {
    fn window(&self, hwnd: Hwnd) -> Result<&Window, Halt> {
        self.windows.get(&hwnd).ok_or(Halt::Broken(Broken::State("確かめたウィンドウが無い")))
    }

    /// 子 `hwnd` に、見える兄弟が重なるか。
    fn overlaps_sibling(&self, window: &Window, hwnd: Hwnd) -> bool {
        let Family::Child { parent, .. } = window.family else { return false };
        let Some(outer) = self.windows.get(&parent) else { return false };
        for &other in &outer.children {
            if other != hwnd && self.windows.get(&other).is_some_and(|other| other.visible() && !other.window.intersect(window.window).is_empty()) {
                return true;
            }
        }
        false
    }

    /// 呼び方を確かめてから、DC の長方形を決める。
    fn aimed(&self, aim: Aim) -> Result<Step<Cutter, Next>, Halt> {
        if self.kept.keeps_dc(aim.hwnd) {
            return Err(refused());
        }
        if !aim.wanted.window {
            return self.limit(aim, Extent::Client);
        }
        let window = self.window(aim.hwnd)?;
        if matches!(window.family, Family::Child { .. }) && window.window == window.client() {
            return self.limit(aim, Extent::Client);
        }
        if window.style & WS_CLIPCHILDREN != 0 {
            return Err(refused());
        }
        Ok(Step::Ask(Cutter::Frame { hwnd: aim.hwnd, window: window.window }, Next::Layering(aim)))
    }

    /// 親の面を借りる子と重なる兄弟を拒み、領域があれば中身を頼み、無ければ DC を頼む。
    fn limit(&self, aim: Aim, extent: Extent) -> Result<Step<Cutter, Next>, Halt> {
        let window = self.window(aim.hwnd)?;
        let child = matches!(window.family, Family::Child { .. });
        if aim.wanted.parent && child || aim.wanted.siblings && child && self.overlaps_sibling(window, aim.hwnd) {
            return Err(refused());
        }
        if aim.wanted.cut.is_some() {
            return Ok(Step::Ask(Cutter::CutRegion { region: aim.region }, Next::Cutting(aim, extent)));
        }
        self.make(aim, extent, None)
    }

    /// 子と領域を除いた限りを置いた DC を頼む。`cut` は呼び手の領域の中身と使い方。
    fn make(&self, aim: Aim, extent: Extent, cut: Option<(Cut, Region)>) -> Result<Step<Cutter, Next>, Halt> {
        let window = self.window(aim.hwnd)?;
        let area = match extent {
            Extent::Client => window.client(),
            Extent::Whole => window.window,
        };
        let origin = Point { x: area.left, y: area.top };
        let (at, size) = shapes::relative(origin, area);
        let mut limit = Region::rect(Area::at(at, size));
        let mut limited = false;
        if aim.wanted.children {
            for child in &window.children {
                let Some(child) = self.windows.get(child).filter(|child| child.visible()) else { continue };
                let (at, size) = shapes::relative(origin, child.window);
                limit = limit.without(Area::at(at, size));
                limited = true;
            }
        }
        let mut discard = None;
        if let Some((how, given)) = cut {
            let given = given.offset(shift(origin));
            limit = match how {
                Cut::Intersect => limit.intersect_region(&given),
                Cut::Exclude => given.areas().iter().fold(limit, |left, area| left.without(*area)),
            };
            limited = true;
            discard = Some(aim.region);
        }
        Ok(Step::Ask(Cutter::Make { hwnd: aim.hwnd, extent, system: limited.then_some(limit), discard }, Next::Making))
    }
}

/// `GetDCEx(hWnd, hrgnClip, flags)`。
///
/// # 契約
/// - 拒む: 測っていない旗、別のプロセスのウィンドウ、CS_OWNDC か CS_CLASSDC のウィンドウ、画面に旗か領域を添える呼び方、重なる兄弟のある CLIPSIBLINGS、親の面を借りられる子の PARENTCLIP、領域でない領域のハンドル、枠のある子の WINDOW、WS_CLIPCHILDREN の WINDOW なら `End`
/// - 後: CACHE が無ければ 0、無いウィンドウは最後のエラー 1400 の 0、他はウィンドウの描ける所に旗と領域の限りを置いた DC @test(the_limit_is_the_client_without_the_children_and_the_cut) @test(sake::guests dcex::the_default_host_matches_windows)
pub struct GetDcEx;

impl Operation for GetDcEx {
    type Args = (Hwnd, Hrgn, Flags);
    type State<'a> = Cutting<'a>;
    type Ask = Cutter;
    type Next = Next;

    fn start(view: Cutting<'_>, (hwnd, region, flags): Self::Args) -> Result<Step<Cutter, Next>, Halt> {
        let wanted = match read(flags.0) {
            Read::Cached(wanted) => wanted,
            Read::Uncached => {
                return match view.windows.get(&hwnd) {
                    Some(_) if !view.kept.keeps_dc(hwnd) => Ok(Step::Done(Answer::new(0))),
                    Some(_) | None => Err(refused()),
                };
            }
            Read::Unmeasured => return Err(refused()),
        };
        if screen_window(hwnd.0) {
            let plain = wanted == Wanted { window: false, children: false, siblings: false, parent: false, cut: None };
            return if plain && region.0 == 0 { Ok(Step::Ask(Cutter::Screen, Next::Making)) } else { Err(refused()) };
        }
        let Some(window) = view.windows.get(&hwnd) else { return Ok(Step::Done(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0))) };
        let aim = Aim { hwnd, region, wanted };
        if window.thread != view.thread {
            return Ok(Step::Ask(Cutter::SameProcess { owner: window.thread }, Next::Checking(aim)));
        }
        view.aimed(aim)
    }

    fn resume(view: Cutting<'_>, next: Next, reply: Cutted) -> Result<Step<Cutter, Next>, Halt> {
        match (next, reply) {
            (Next::Checking(aim), Cutted::Checked) => view.aimed(aim),
            (Next::Layering(aim), Cutted::Frame(Layer::Held)) => view.limit(aim, Extent::Whole),
            (Next::Layering(_), Cutted::Frame(Layer::Refused)) => Err(refused()),
            (Next::Cutting(aim, extent), Cutted::Region(given)) => {
                let (Some(how), Some(given)) = (aim.wanted.cut, given) else { return Err(refused()) };
                view.make(aim, extent, Some((how, given)))
            }
            (Next::Making, Cutted::Dc(dc)) => Ok(Step::Done(Answer::new(dc))),
            (Next::Checking(_) | Next::Layering(_) | Next::Cutting(..) | Next::Making, Cutted::Checked | Cutted::Frame(_) | Cutted::Region(_) | Cutted::Dc(_)) => {
                Err(Halt::Broken(Broken::State("GetDCEx の頼みの答えが合わない")))
            }
        }
    }
}
