//! 最小化したウィンドウの控えと、GetWindowPlacement (Windows 実機 guest/minimize.golden)。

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
use crate::styles::WS_MAXIMIZE;
use crate::window::Family;
use crate::windows::Windows;

/// SW_SHOWNORMAL。
pub const SW_SHOWNORMAL: u32 = 1;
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
/// 子か隠れたウィンドウ、最大化したウィンドウ、length が 44 でないか読み書きできない WINDOWPLACEMENT、[`missing`] の拒むもの。
///
/// # 契約
/// - 後: [`placement`] の 11 語を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_placement_is_written_for_a_shown_window) @test(sake::guests minimize::the_default_host_matches_windows)
pub fn get_window_placement(mut view: View<'_>, (hwnd, out): (Hwnd, Va)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    if !window.visible() || !matches!(window.family, Family::Top | Family::Owned { .. }) {
        return Err(refused(User32Case::PlacementOtherWindow));
    }
    if window.style & WS_MAXIMIZE != 0 {
        return Err(refused(User32Case::ZoomedPlacement));
    }
    let window = window.window;
    if !matches!(view.guest.words::<1>(out), Ok([PLACEMENT_LEN])) {
        return Err(refused(User32Case::PlacementShape));
    }
    let bytes: Vec<u8> = placement(view.iconics.parked(hwnd), window).iter().flat_map(|word| word.to_le_bytes()).collect();
    view.guest.write(out, &bytes).map_err(|_| refused(User32Case::PlacementShape))?;
    Ok(Answer::new(TRUE))
}
