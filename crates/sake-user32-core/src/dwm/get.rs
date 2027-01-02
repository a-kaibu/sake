//! dwmapi の、合成と枠を読む関数と、枠を広げる・ぼかす指定 (CI の Windows 実機 guest/dwmget.golden)。
//!
//! CI の Windows は合成が有効で 96 DPI。`DwmDefWindowProc` は、枠を広げる前も後も、見出しのボタンの上でも、0x400 より小さいどの
//! メッセージも扱わない。最後のエラーを変えない関数のうち、NULL を渡した `DwmIsCompositionEnabled`、番号 0 を聞いた
//! `DwmGetWindowAttribute`、成功した `DwmExtendFrameIntoClientArea` は、プロセスで最初の一回だけ最後のエラーを 0 にする。

use sake_geom::Rect;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{DataLength, EnumNumber, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use super::{CLOAK, Composition, DwmapiCase, E_HANDLE, E_INVALIDARG, Framed, NC_POLICY, S_OK, TOO_SMALL, Target, VALUE_SIZE, refused, target};
use crate::styles::{WS_CAPTION, WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZE, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME};
use crate::window::{Family, Window};
use crate::winframe::WS_EX_TOOLWINDOW;
use crate::windows::Windows;

/// DWMWA_NCRENDERING_ENABLED。
const NC_ENABLED: u32 = 1;
/// DWMWA_CAPTION_BUTTON_BOUNDS。
const BUTTONS: u32 = 5;
/// DWMWA_EXTENDED_FRAME_BOUNDS。
const FRAME_BOUNDS: u32 = 9;
/// DWMWA_CLOAKED。
const CLOAKED: u32 = 14;
/// DWMWA_VISIBLE_FRAME_BORDER_THICKNESS。
const BORDER_THICKNESS: u32 = 37;
/// 値を読み返せる番号 (ダークモードの枠、角の丸め方)。
const READ_BACK: [u32; 2] = [20, 33];
/// 置いていない時と 0 を置いた時だけ測った番号。どれも 0 を返す。
const ZERO_UNTIL_SET: [u32; 4] = [15, 16, 19, 38];
/// 置くだけの番号。聞くと ERROR_INVALID_PARAMETER。
const SET_ONLY: [u32; 11] = [2, 3, 4, 6, 7, 10, 11, 12, 13, 39, 40];
/// 聞くと最後のエラーを変えずに断る番号。
const fn silent(attribute: u32) -> bool {
    matches!(attribute, 8 | 17 | 18 | 21..=32 | 34..=36)
}
/// DWM_CLOAKED_APP と DWM_CLOAKED_INHERITED。
const CLOAKED_APP: u32 = 1;
const CLOAKED_INHERITED: u32 = 4;
/// DWMNCRP_DISABLED と DWMNCRP_USEWINDOWSTYLE。
const POLICY_DISABLED: u32 = 1;
const POLICY_STYLE: u32 = 0;

/// ハンドルが最上位でも子でもないときの、読める番号の答え。
const NO_WINDOW: Answer = Answer::fail(WinError::INVALID_HANDLE, E_HANDLE);

const fn invalid_window() -> Answer {
    Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_INVALIDARG)
}

/// 最初の一回だけ最後のエラーを 0 にする答え。
const fn once(seen: &mut bool, value: u32) -> Answer {
    if core::mem::replace(seen, true) { Answer::new(value) } else { Answer::fail(WinError::SUCCESS, value) }
}

fn write(guest: &mut Guest<'_>, at: Va, words: &[u32]) -> Result<Answer, Halt> {
    refuse_fault(guest.write_words(at, words), DwmapiCase::UnwritableReceiver)?;
    Ok(Answer::new(S_OK))
}

/// `DwmIsCompositionEnabled(受け取り先)`。
///
/// # 契約
/// - 拒む: 書けない受け取り先
/// - 後: NULL は E_INVALIDARG、他は TRUE を書いて S_OK @test(composition_is_always_on)
///
/// # Errors
/// 上の拒むもの。
pub fn is_composition_enabled(mut view: Framed<'_>, (enabled,): (Va,)) -> Result<Answer, Halt> {
    if enabled.get() == 0 {
        return Ok(once(&mut view.composition.refused_null, E_INVALIDARG));
    }
    write(&mut view.guest, enabled, &[TRUE])
}

/// 合成が枠を描くか。
///
/// # 契約
/// - 拒む: 置いた描き方が「窓の様式に従う」と「描かない」の他、見出しの無い太い枠の窓
/// - 後: 描かないと置いていなければ、見出しがあるとき @test(the_frame_follows_the_style)
fn rendered(composition: &Composition, hwnd: Hwnd, window: &Window) -> Result<bool, Halt> {
    match composition.attribute(hwnd, NC_POLICY) {
        None | Some(POLICY_STYLE) if window.style & WS_CAPTION == WS_CAPTION => Ok(true),
        None | Some(POLICY_STYLE) if window.style & WS_THICKFRAME != 0 => Err(refused(DwmapiCase::UnmeasuredFrame)),
        None | Some(POLICY_STYLE | POLICY_DISABLED) => Ok(false),
        Some(_) => Err(refused(DwmapiCase::UnmeasuredPolicy)),
    }
}

/// 見出しのボタンの並ぶ所 (ウィンドウの左上が原点)。
///
/// # 契約
/// - 拒む: 最大化か最小化した窓、最小化と最大化の片方だけの窓
/// - 後: 枠を描かない窓は空の長方形。見出しの窓は右端が幅より 7 内側で高さ 30、システムメニューが無ければ幅 0、閉じるだけなら 49、
///   三つなら 146 @test(the_buttons_are_at_the_right_edge)
fn buttons(window: &Window, framed: bool) -> Result<Rect<i32>, Halt> {
    if !framed {
        return Ok(Rect { left: 0, top: 0, right: 0, bottom: 0 });
    }
    if window.style & (WS_MAXIMIZE | WS_MINIMIZE) != 0 {
        return Err(refused(DwmapiCase::UnmeasuredFrame));
    }
    let right = window.window.right.saturating_sub(window.window.left).saturating_sub(7);
    let boxes = (window.style & WS_MINIMIZEBOX != 0, window.style & WS_MAXIMIZEBOX != 0);
    let wide = match (window.style & WS_SYSMENU != 0, window.ex_style & WS_EX_TOOLWINDOW != 0, boxes) {
        (false, _, _) => 0,
        (true, true, _) | (true, false, (false, false)) => 49,
        (true, false, (true, true)) => 146,
        (true, false, (true, false) | (false, true)) => return Err(refused(DwmapiCase::UnmeasuredFrame)),
    };
    Ok(Rect { left: right.saturating_sub(wide), top: 0, right, bottom: 30 })
}

/// 影を除いた枠の長方形 (画面の座標)。
///
/// # 契約
/// - 拒む: 最大化か最小化した窓、見出しの無い太い枠の窓
/// - 後: 見出しの窓は左右と下が 7 内側、他は窓の長方形 @test(the_frame_bounds_leave_the_shadow_out)
fn frame_bounds(window: &Window) -> Result<Rect<i32>, Halt> {
    let captioned = window.style & WS_CAPTION == WS_CAPTION;
    if window.style & (WS_MAXIMIZE | WS_MINIMIZE) != 0 || (!captioned && window.style & WS_THICKFRAME != 0) {
        return Err(refused(DwmapiCase::UnmeasuredFrame));
    }
    let inset = if captioned { 7 } else { 0 };
    let Rect { left, top, right, bottom } = window.window;
    Ok(Rect { left: left.saturating_add(inset), top, right: right.saturating_sub(inset), bottom: bottom.saturating_sub(inset) })
}

/// 隠す指定の値。子は先祖の指定を受け継ぐ。
///
/// # 契約
/// - 拒む: 隠した持ち主を持つ窓
/// - 後: 自分の指定は 1、先祖の指定は 4 を足す @test(a_cloak_is_inherited)
fn cloak(composition: &Composition, windows: &Windows, hwnd: Hwnd) -> Result<u32, Halt> {
    let cloaked = |at: Hwnd| composition.attribute(at, CLOAK).is_some_and(|value| value != 0);
    let mut value = if cloaked(hwnd) { CLOAKED_APP } else { 0 };
    let mut next = hwnd;
    while let Some(window) = windows.get(&next) {
        next = match window.family {
            Family::Child { parent, .. } => parent,
            Family::Top => break,
            Family::Owned { owner, .. } => {
                if cloaked(owner) {
                    return Err(refused(DwmapiCase::UnmeasuredFrame));
                }
                break;
            }
        };
        if cloaked(next) {
            value = value | CLOAKED_APP | CLOAKED_INHERITED;
        }
    }
    Ok(value)
}

/// `DwmGetWindowAttribute(ウィンドウ, 番号, 受け取り先, 大きさ)`。
///
/// # 契約
/// - 拒む: 40 より大きい番号、デスクトップと無いハンドルの測っていない番号、書けない受け取り先、測っていない枠の状態
/// - 後: NULL の受け取り先か 4 バイトより小さい大きさは E_INVALIDARG。長方形の番号は 16 バイトに足りなければ
///   ERROR_INSUFFICIENT_BUFFER、枠の太さは 4 バイトの他は E_INVALIDARG。他はウィンドウの種類と番号ごとの値か答え
///   @test(sake::guests dwmget::the_default_host_matches_windows) @test(sake::guests x64dwmget::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_window_attribute(mut view: Framed<'_>, (hwnd, attribute, value, size): (Hwnd, EnumNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let attribute = attribute.0;
    if value.get() == 0 || size.0 < VALUE_SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if attribute > super::MEASURED_LAST {
        return Err(refused(DwmapiCase::UnmeasuredAttribute));
    }
    let kind = target(view.windows, hwnd);
    let measured = matches!(attribute, NC_ENABLED | BUTTONS | FRAME_BOUNDS | CLOAKED | BORDER_THICKNESS);
    match kind {
        Target::Missing | Target::Desktop if !measured => return Err(refused(DwmapiCase::UnmeasuredAttribute)),
        Target::Missing if attribute == BORDER_THICKNESS => return Ok(Answer::fail(WinError::INVALID_PARAMETER, E_HANDLE)),
        Target::Desktop if attribute == CLOAKED => return write(&mut view.guest, value, &[0]),
        Target::Desktop if attribute == BORDER_THICKNESS => {}
        Target::Missing | Target::Desktop => return Ok(NO_WINDOW),
        Target::TopLevel | Target::Child => {}
    }
    if attribute == 0 {
        return Ok(if kind == Target::TopLevel { once(&mut view.composition.refused_zero, E_INVALIDARG) } else { Answer::new(E_INVALIDARG) });
    }
    if SET_ONLY[..9].contains(&attribute) || (kind == Target::TopLevel && SET_ONLY.contains(&attribute)) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, E_INVALIDARG));
    }
    if silent(attribute) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if attribute == BORDER_THICKNESS {
        return if kind == Target::Child || size.0 != VALUE_SIZE { Ok(Answer::new(E_INVALIDARG)) } else { write(&mut view.guest, value, &[1]) };
    }
    if attribute == CLOAKED {
        let cloaked = cloak(view.composition, view.windows, hwnd)?;
        return write(&mut view.guest, value, &[cloaked]);
    }
    let Some(window) = view.windows.get(&hwnd).filter(|_| kind == Target::TopLevel) else { return Ok(NO_WINDOW) };
    if matches!(attribute, BUTTONS | FRAME_BOUNDS) {
        if size.0 < 16 {
            return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, TOO_SMALL));
        }
        let rect = if attribute == BUTTONS { buttons(window, rendered(view.composition, hwnd, window)?)? } else { frame_bounds(window)? };
        return write(&mut view.guest, value, &[rect.left, rect.top, rect.right, rect.bottom].map(i32::cast_unsigned));
    }
    if attribute == NC_ENABLED {
        let framed = rendered(view.composition, hwnd, window)?;
        return write(&mut view.guest, value, &[u32::from(framed)]);
    }
    let set = view.composition.attribute(hwnd, attribute);
    if READ_BACK.contains(&attribute) {
        return write(&mut view.guest, value, &[set.absent(Absent::Omitted, 0)]);
    }
    if ZERO_UNTIL_SET.contains(&attribute) && set.is_none_or(|set| set == 0) {
        return write(&mut view.guest, value, &[0]);
    }
    Err(refused(DwmapiCase::UnmeasuredAttribute))
}

/// `DwmExtendFrameIntoClientArea(ウィンドウ, 余白)`。広げた枠は画面の合成だけに現れる。
///
/// # 契約
/// - 拒む: 読めない余白 (Windows はアクセス違反)
/// - 後: 子とデスクトップは E_INVALIDARG、無いハンドルは E_INVALIDARG と ERROR_INVALID_WINDOW_HANDLE、最上位は S_OK @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn extend_frame(mut view: Framed<'_>, (hwnd, margins): (Hwnd, Va)) -> Result<Answer, Halt> {
    let _: [u8; 16] = refuse_fault(view.guest.read(margins), DwmapiCase::UnreadableValue)?;
    Ok(match target(view.windows, hwnd) {
        Target::TopLevel => once(&mut view.composition.extended, S_OK),
        Target::Child | Target::Desktop => Answer::new(E_INVALIDARG),
        Target::Missing => invalid_window(),
    })
}

/// `DwmEnableBlurBehindWindow(ウィンドウ, 指定)`。ぼかしは画面の合成だけに現れる。
///
/// # 契約
/// - 拒む: 読めない指定、デスクトップ
/// - 後: 無いハンドルは ERROR_INVALID_WINDOW_HANDLE、子と NULL の指定と、旗が 1 から 7 の外は E_INVALIDARG、他は S_OK @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn enable_blur(mut view: Framed<'_>, (hwnd, blur): (Hwnd, Va)) -> Result<Answer, Halt> {
    match target(view.windows, hwnd) {
        Target::Missing => return Ok(invalid_window()),
        Target::Child => return Ok(Answer::new(E_INVALIDARG)),
        Target::Desktop => return Err(refused(DwmapiCase::UnmeasuredAttribute)),
        Target::TopLevel => {}
    }
    if blur.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let flags = u32::from_le_bytes(refuse_fault(view.guest.read(blur), DwmapiCase::UnreadableValue)?);
    Ok(Answer::new(if (1..=7).contains(&flags) { S_OK } else { E_INVALIDARG }))
}

/// `DwmDefWindowProc(ウィンドウ, メッセージ, wParam, lParam, 結果)`。
///
/// # 契約
/// - 拒む: 0x400 以上のメッセージ
/// - 後: 扱わずに FALSE。結果の受け取り先には書かない @test(the_default_procedure_handles_nothing)
///
/// # Errors
/// 上の拒むもの。
pub fn def_window_proc(_view: Framed<'_>, (_, message, _, _, _): (Hwnd, EnumNumber, Number, Number, Va)) -> Result<Answer, Halt> {
    if message.0 >= 0x400 {
        return Err(refused(DwmapiCase::UnmeasuredMessage));
    }
    Ok(Answer::new(FALSE))
}

/// `DwmEnableComposition(する)`。合成は止められず、どの値も S_OK。
///
/// # 契約
/// - 後: S_OK @test(composition_is_always_on)
///
/// # Errors
/// 無い。
pub const fn enable_composition(_view: Framed<'_>, (_,): (Number,)) -> Result<Answer, Halt> {
    Ok(Answer::new(S_OK))
}

/// `DwmFlush()`。合成の待ちは無い。
///
/// # 契約
/// - 後: S_OK @test(composition_is_always_on)
///
/// # Errors
/// 無い。
pub const fn flush(_view: Framed<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(S_OK))
}

/// `DwmInvalidateIconicBitmaps(ウィンドウ)`。タスクバーの絵は無い。
///
/// # 契約
/// - 拒む: NULL とデスクトップ
/// - 後: ゲストのウィンドウは S_OK、無いハンドルは E_INVALIDARG と ERROR_INVALID_WINDOW_HANDLE @test(only_top_windows_take_frame_settings)
///
/// # Errors
/// 上の拒むもの。
pub fn invalidate_iconic(view: Framed<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    match target(view.windows, hwnd) {
        Target::TopLevel | Target::Child => Ok(Answer::new(S_OK)),
        Target::Missing if hwnd.0 != 0 => Ok(invalid_window()),
        Target::Missing | Target::Desktop => Err(refused(DwmapiCase::UnmeasuredAttribute)),
    }
}

#[cfg(test)]
mod tests;
