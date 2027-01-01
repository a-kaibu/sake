//! 最小化したウィンドウの控えと、GetWindowPlacement (Windows 実機 guest/minimize.golden)。

pub mod operations;
#[cfg(test)]
mod tests;

use sake_geom::Rect;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::styles::{WS_MAXIMIZE, WS_MINIMIZE};
use crate::window::Family;
use crate::windows::Windows;

/// SW_SHOWNORMAL。
pub const SW_SHOWNORMAL: u32 = 1;
/// SW_HIDE。
const SW_HIDE: u32 = 0;
/// SW_SHOWMINIMIZED。
pub const SW_SHOWMINIMIZED: u32 = 2;
/// 最小化したウィンドウの左上 (横も縦も)。
pub const OUTSIDE: i32 = -32000;
/// WINDOWPLACEMENT の長さ。
const PLACEMENT_LEN: u32 = 44;

/// 最小化で Z 順を変えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Order {
    /// 一番後ろへ下げる (SW_MINIMIZE・SW_SHOWMINNOACTIVE)。
    Lowered,
    /// 変えない (SW_SHOWMINIMIZED・CloseWindow)。
    Kept,
}

/// 最小化したことのあるウィンドウの控え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Parked {
    /// 最小化してある。
    Minimized {
        /// 最小化する前の長方形。
        normal: Rect<i32>,
        /// Z 順を変えたか。
        order: Order,
    },
    /// 元に戻した。
    Restored,
}

/// 最小化したことのあるウィンドウ。元に戻しても、壊すまで覚える (GetWindowPlacement の答えが変わる)。
#[derive(Debug, Default, Save)]
pub struct Iconics(BTreeMap<Hwnd, Parked>);

impl Iconics {
    /// ウィンドウ `hwnd` を最小化してあるか。
    #[must_use]
    pub fn minimized(&self, hwnd: Hwnd) -> bool {
        matches!(self.0.get(&hwnd), Some(Parked::Minimized { .. }))
    }

    /// 最小化してあるウィンドウ (番号の小さいものから)。
    #[must_use]
    pub fn first_minimized(&self) -> Option<Hwnd> {
        self.0.iter().find_map(|(hwnd, parked)| matches!(parked, Parked::Minimized { .. }).then_some(*hwnd))
    }

    /// `hwnd` の控え。
    #[must_use]
    pub fn parked(&self, hwnd: Hwnd) -> Option<Parked> {
        self.0.get(&hwnd).copied()
    }

    /// `hwnd` を、長方形 `normal` から `order` で最小化した。
    pub fn park(&mut self, hwnd: Hwnd, normal: Rect<i32>, order: Order) {
        self.0.insert(hwnd, Parked::Minimized { normal, order });
    }

    /// `hwnd` を元に戻した。前の控えを返す。
    pub fn unpark(&mut self, hwnd: Hwnd) -> Option<Parked> {
        self.0.insert(hwnd, Parked::Restored)
    }

    /// 壊したウィンドウを忘れる。
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }
}

/// GetWindowPlacement の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 最小化の控え。
    pub iconics: &'a Iconics,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 控え `parked` と今の長方形 `window` からの、WINDOWPLACEMENT の 11 語。ptMinPosition は、一度でも最小化していれば画面の外を指す。
///
/// # 契約
/// - 後: 上の通り @test(the_placement_remembers_the_minimizing)
const fn placement(parked: Option<Parked>, window: Rect<i32>) -> [u32; 11] {
    let (show, least, normal) = match parked {
        Some(Parked::Minimized { normal, .. }) => (SW_SHOWMINIMIZED, OUTSIDE, normal),
        Some(Parked::Restored) => (SW_SHOWNORMAL, OUTSIDE, window),
        None => (SW_SHOWNORMAL, -1, window),
    };
    let least = least.cast_unsigned();
    let Rect { left, top, right, bottom } = normal;
    [PLACEMENT_LEN, 0, show, least, least, u32::MAX, u32::MAX, left.cast_unsigned(), top.cast_unsigned(), right.cast_unsigned(), bottom.cast_unsigned()]
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(sake_core::end::Case::from(case))
}

/// `GetWindowPlacement`。
///
/// # Errors
///
/// 最大化したウィンドウ、親の無い子、書けない WINDOWPLACEMENT、[`missing`] の拒むもの。
///
/// # 契約
/// - 後: 渡した length を見ないで [`placement`] の 11 語を書いて TRUE (guest/placechild.golden の child.zero)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_placement_is_written_for_a_top_window) @test(sake::guests placehidden::the_default_host_matches_windows) @test(sake::guests placechild::the_default_host_matches_windows)
pub fn get_window_placement(mut view: View<'_>, (hwnd, out): (Hwnd, Va)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    if window.style & WS_MAXIMIZE != 0 {
        return Err(refused(User32Case::ZoomedPlacement));
    }
    // 子の置き場は親のクライアント領域の左上からの座標 (guest/placechild.golden)。
    let origin = match window.family {
        Family::Child { parent, .. } => view.windows.get(&parent).ok_or(refused(User32Case::MissingWindow))?.client(),
        Family::Top | Family::Owned { .. } => Rect { left: 0, top: 0, right: 0, bottom: 0 },
    };
    let Rect { left, top, right, bottom } = window.window;
    let window = Rect {
        left: left.wrapping_sub(origin.left),
        top: top.wrapping_sub(origin.top),
        right: right.wrapping_sub(origin.left),
        bottom: bottom.wrapping_sub(origin.top),
    };
    let bytes: Vec<u8> = placement(view.iconics.parked(hwnd), window).iter().flat_map(|word| word.to_le_bytes()).collect();
    view.guest.write(out, &bytes).map_err(|_| refused(User32Case::PlacementShape))?;
    Ok(Answer::new(TRUE))
}

/// SetWindowPlacement に渡された WINDOWPLACEMENT の、length の後の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// flags。
    pub flags: u32,
    /// showCmd。
    pub show: u32,
    /// ptMinPosition と ptMaxPosition。
    pub ends: [u32; 4],
    /// rcNormalPosition。
    pub normal: Rect<i32>,
}

/// SetWindowPlacement で置くウィンドウ。
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// ハンドル。
    pub hwnd: Hwnd,
}

/// 置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// 移す長方形 (左、上、幅、高さ)。
    pub given: [i32; 4],
    /// 移した後で SW_SHOWNORMAL と同じに見せる。
    pub show: bool,
}

/// 見えない最上位のウィンドウを置く形。MoveWindow と同じに移し、SW_SHOWNORMAL なら続けて ShowWindow と同じに見せる
/// (guest/placeset.golden)。
///
/// # Errors
///
/// 無いウィンドウ、子か見えるか最大化か最小化したウィンドウ、flags か最小化と最大化の位置のある指定、SW_HIDE と SW_SHOWNORMAL の
/// 他の showCmd は、測っていない `PlacementOtherWindow`。
///
/// # 契約
/// - 後: 上の通り @test(only_a_hidden_top_window_takes_a_placement)
pub fn hidden_target(Placed { windows, hwnd }: Placed<'_>, Asked { flags, show, ends, normal }: Asked) -> Result<Placing, User32Case> {
    let window = windows.get(&hwnd).ok_or(User32Case::PlacementOtherWindow)?;
    let top = matches!(window.family, Family::Top | Family::Owned { .. });
    let asked = show == SW_HIDE || show == SW_SHOWNORMAL;
    if !top || window.visible() || window.style & (WS_MAXIMIZE | WS_MINIMIZE) != 0 || flags != 0 || !asked || ends != [u32::MAX; 4] {
        return Err(User32Case::PlacementOtherWindow);
    }
    let Rect { left, top, right, bottom } = normal;
    Ok(Placing { given: [left, top, right.wrapping_sub(left), bottom.wrapping_sub(top)], show: show == SW_SHOWNORMAL })
}
