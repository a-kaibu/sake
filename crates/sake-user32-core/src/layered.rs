//! SetLayeredWindowAttributes と GetLayeredWindowAttributes (Windows 実機 guest/layered.golden)。
//!
//! 指定は gdi32 の面の表が持つ ([`sake_gdi32_core::windowed::layered`])。ウィンドウを重ねるか (WS_EX_LAYERED) が変わると指定は無くなる。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_gdi32_core::windowed::layered::{Blend, LWA_ALPHA, LWA_COLORKEY, Seen};
use sake_host::screen::Viewer;
use sake_winapi::args::{Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::gesture::near;
use crate::stray::{Strays, missing};
use crate::window::{DESKTOP, Family, Window};
use crate::windows::Windows;

sake_core::cases! {
    /// 重ねるウィンドウの関数の扱わない使い方。
    LayeredCase {
        LayeredChild = "子の重ねるウィンドウの SetLayeredWindowAttributes と GetLayeredWindowAttributes (Windows で測っていない)",
    }
}

/// ウィンドウを引くのに読む状態。
#[derive(Clone, Copy)]
pub struct Table<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 指定を置く関数に貸す状態。
pub struct Setting<'a> {
    /// ウィンドウ。
    pub windows: &'a mut Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 面の表。
    pub surfaces: &'a mut WindowSurfaces,
    /// 画面を見せる先。
    pub viewer: Viewer<'a>,
}

/// 指定を読む関数に貸す状態。
pub struct Reading<'a> {
    /// ウィンドウの表。
    pub table: Table<'a>,
    /// 面の表。
    pub surfaces: &'a WindowSurfaces,
    /// メモリ。
    pub guest: Guest<'a>,
}

/// 指定を持てるウィンドウ `hwnd` の指定。持てないウィンドウは `Err` の答え。
///
/// # 契約
/// - 拒む: 子の重ねるウィンドウ、別のスレッドのウィンドウ、[`missing`] の拒むハンドル
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、デスクトップと重ねないウィンドウは ERROR_INVALID_PARAMETER の FALSE @test(only_layered_top_windows_keep_attributes)
fn layered(table: Table<'_>, surfaces: &WindowSurfaces, hwnd: Hwnd) -> Result<Result<Option<Blend>, Answer>, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, FALSE);
    if hwnd.0 == DESKTOP {
        return Ok(Err(invalid));
    }
    let Some(window) = table.windows.get(&hwnd) else { return missing(&table.strays, hwnd, FALSE).map(Err) };
    table.windows.owned_by_thread(hwnd, table.thread).map_err(|case| Halt::Refused(Case::from(case)))?;
    if child_layer(window) {
        return Err(Halt::Refused(Case::from(LayeredCase::LayeredChild)));
    }
    Ok(match surfaces.layering(hwnd) {
        Seen::Plain => Err(invalid),
        Seen::Unset => Ok(None),
        Seen::Blended(blend) => Ok(Some(blend)),
    })
}

/// WS_EX_LAYERED のある子か。
///
/// # 契約
/// - 後: 上の通り @test(only_layered_top_windows_keep_attributes)
const fn child_layer(window: &Window) -> bool {
    matches!(window.family, Family::Child { .. }) && window.ex_style & crate::winframe::WS_EX_LAYERED != 0
}

/// ウィンドウ `hwnd` を重ねるウィンドウにする (`layered` が偽なら戻す)。重ねるかが変わったら指定は無くなり、`true`。
///
/// # 契約
/// - 後: 面の表は [`WindowSurfaces::layer`]。変わったウィンドウは全く透けるウィンドウでない @test(a_restyled_window_forgets_its_attributes)
pub fn relayer(windows: &mut Windows, surfaces: &mut WindowSurfaces, hwnd: Hwnd, layered: bool) -> bool {
    if (surfaces.layering(hwnd) != Seen::Plain) == layered {
        return false;
    }
    surfaces.layer(hwnd, layered);
    windows.set_clear(hwnd, false);
    true
}

/// SetLayeredWindowAttributes(ウィンドウ, 抜く色, 不透明さ, 旗)。
///
/// # 契約
/// - 拒む: [`layered`] の拒むウィンドウ
/// - 後: [`layered`] の拒まないウィンドウの FALSE の他、LWA_COLORKEY と LWA_ALPHA の他の旗は ERROR_INVALID_PARAMETER の FALSE。置いたら指定は
///   [`Blend::with`] で、画面をもう一度見せて TRUE @test(a_set_attribute_is_read_back)
pub fn set_attributes(mut view: Setting<'_>, (hwnd, key, alpha, flags): (Hwnd, Number, Number, Number)) -> Result<Answer, Halt> {
    let table = Table { windows: view.windows, strays: view.strays, thread: view.thread };
    if let Err(answer) = layered(table, view.surfaces, hwnd)? {
        return Ok(answer);
    }
    if flags.0 & !(LWA_COLORKEY | LWA_ALPHA) != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let [low, ..] = alpha.0.to_le_bytes();
    let asked = Blend { key: key.0, alpha: low, flags: flags.0 };
    view.surfaces.blend(hwnd, asked);
    view.windows.set_clear(hwnd, matches!(view.surfaces.layering(hwnd), Seen::Blended(blend) if blend.opacity() == 0));
    view.surfaces.present(&mut view.viewer, hwnd);
    Ok(Answer::new(TRUE))
}

/// GetLayeredWindowAttributes(ウィンドウ, 抜く色, 不透明さ, 旗)。
///
/// # 契約
/// - 拒む: [`layered`] の拒むウィンドウ
/// - 後: 指定の前は FALSE で最後のエラーは変えない。指定があれば NULL でない出力に色・不透明さ・旗を書いて TRUE @test(a_set_attribute_is_read_back)
pub fn get_attributes(mut view: Reading<'_>, (hwnd, key, alpha, flags): (Hwnd, Ptr, Ptr, Ptr)) -> Result<Answer, Halt> {
    let blend = match layered(view.table, view.surfaces, hwnd)? {
        Ok(Some(blend)) => blend,
        Ok(None) => return Ok(Answer::new(FALSE)),
        Err(answer) => return Ok(answer),
    };
    if key != Ptr::new(0) {
        view.guest.write(near(key)?, &blend.key.to_le_bytes())?;
    }
    if alpha != Ptr::new(0) {
        view.guest.write(near(alpha)?, &[blend.alpha])?;
    }
    if flags != Ptr::new(0) {
        view.guest.write(near(flags)?, &blend.flags.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}
