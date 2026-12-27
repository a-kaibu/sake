//! DPI を指定して寸法を聞く関数の処理 (GetSystemMetricsForDpi・AdjustWindowRectExForDpi・SystemParametersInfoForDpi)。値は
//! [`super::metrics`]、誤りの形は guest/dpimetrics.golden。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::Rect;
use sake_winapi::args::{Bool32, Flags, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::metrics::Dpi;
use super::prepared::shares_plain;
use crate::insets::{Insets, Widths, framed};
use crate::styles::{WS_CAPTION, WS_DLGFRAME};

sake_core::cases! {
    /// DPI を指定する寸法の関数の、扱わない使い方。
    DpiSizeCase {
        Dpi = "値を測っていない DPI",
        Metric = "測っていない番号の GetSystemMetricsForDpi",
        Style = "測っていない様式の AdjustWindowRectExForDpi",
        Size = "測っていない大きさの SystemParametersInfoForDpi",
        Version = "Windows 4.0 より前を求める実行ファイルの AdjustWindowRectExForDpi",
    }
}

/// GetSystemMetricsForDpi の番号の終わり (この番号からは ERROR_INVALID_PARAMETER)。
const METRICS_END: u32 = 97;
/// SM_MEDIACENTER (ERROR_FILE_NOT_FOUND)。
const MEDIA_CENTER: u32 = 87;
/// SM_CXSIZE (呼ぶたびに最後のエラーを 0 にする)。
const CAPTION_BUTTON: u32 = 30;

/// SPI_GETICONTITLELOGFONT。
const ICON_TITLE_FONT: u32 = 0x1F;
/// SPI_GETNONCLIENTMETRICS。
const NONCLIENT_METRICS: u32 = 0x29;
/// SPI_GETICONMETRICS。
const ICON_METRICS: u32 = 0x2D;

/// WS_EX_DLGMODALFRAME。
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
/// WS_EX_TOPMOST と WS_EX_ACCEPTFILES と WS_EX_CONTROLPARENT と WS_EX_APPWINDOW (枠を変えない)。
const NEUTRAL_EX: u32 = 0x0000_0008 | 0x0000_0010 | 0x0001_0000 | 0x0004_0000;
/// WS_EX_TOOLWINDOW。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// WS_EX_WINDOWEDGE。
const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// 枠を測った拡張の様式。
const KNOWN_EX: u32 = WS_EX_DLGMODALFRAME | NEUTRAL_EX | WS_EX_TOOLWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE;
/// 枠を測った様式 (WS_POPUP・WS_CHILD・WS_VISIBLE・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_CAPTION・WS_SYSMENU・WS_THICKFRAME・
/// WS_MINIMIZEBOX・WS_MAXIMIZEBOX)。
const KNOWN_STYLES: u32 = 0xDECF_0000;

/// SM_CXEDGE。
const EDGE: i32 = 2;
/// WS_DLGFRAME の枠。
const DIALOG_FRAME: i32 = 3;

/// 96 DPI の GetSystemMetrics の値を引く手段。
#[derive(Clone, Copy)]
pub struct System<L> {
    /// 引くのに要る状態。
    pub lookup: L,
    /// 番号の値。測っていない番号は `None`。
    pub value: fn(L, u32) -> Option<u32>,
}

const fn refused(case: Case) -> Halt {
    Halt::Refused(case)
}

fn measured(dpi: u32) -> Result<Dpi, Halt> {
    Dpi::measured(dpi).ok_or_else(|| refused(DpiSizeCase::Dpi.into()))
}

/// GetSystemMetrics に聞ける番号 (負の数を含む) か。
#[must_use]
pub const fn known_index(index: u32) -> bool {
    index < METRICS_END || index > i32::MAX.cast_unsigned()
}

/// 番号 `index` と DPI `dpi` の GetSystemMetricsForDpi の呼び出しが、画面と違う DPI の SPI_GETNONCLIENTMETRICS の準備も済ませるか。
#[must_use]
pub const fn shares_nonclient(index: Index, dpi: Number) -> bool {
    index.0 == CAPTION_BUTTON && dpi.0 != 0 && !shares_plain(dpi.0)
}

/// `action` が SPI_GETNONCLIENTMETRICS か。
#[must_use]
pub const fn is_nonclient(action: u32) -> bool {
    action == NONCLIENT_METRICS
}

/// `GetSystemMetricsForDpi(番号, DPI)`。
///
/// # Errors
///
/// 測っていない DPI か番号。
pub fn system_metric<L: Copy>(system: System<L>, (index, dpi): (Index, Number)) -> Result<Answer, Halt> {
    if dpi.0 == 0 || (METRICS_END..=i32::MAX.cast_unsigned()).contains(&index.0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if index.0 == MEDIA_CENTER {
        return Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0));
    }
    let dpi = measured(dpi.0)?;
    let value = dpi.metric(index.0).or_else(|| (system.value)(system.lookup, index.0)).ok_or_else(|| refused(DpiSizeCase::Metric.into()))?;
    if index.0 == CAPTION_BUTTON && !shares_plain(dpi.get()) {
        return Ok(Answer::fail(WinError::SUCCESS, value));
    }
    Ok(Answer::new(value))
}

/// 実行ファイルの求める Windows の版で決まる、題名の欄のあるウィンドウの細い枠 (guest/dpimetrics40.golden)。版 4 と 5 は
/// DPI に関わらず WS_DLGFRAME の枠、6 からは DPI の枠。
fn captioned_frame(dpi: Dpi, subsystem_major: u16) -> Result<u32, Halt> {
    match subsystem_major {
        0..=3 => Err(refused(DpiSizeCase::Version.into())),
        4 | 5 => Ok(DIALOG_FRAME.cast_unsigned()),
        6.. => Ok(dpi.captioned_frame()),
    }
}

/// DPI `dpi` での、様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠。
///
/// # Errors
///
/// 測っていない様式か版。
///
/// # 契約
/// - 後: AdjustWindowRectExForDpi の広げる幅 @test(the_frames_match_the_measured_ones)
pub fn frame(dpi: Dpi, subsystem_major: u16, (style, ex_style): (Flags, Flags), menu: bool) -> Result<Insets, Halt> {
    let (style, ex_style) = (style.0, ex_style.0);
    if style & !KNOWN_STYLES != 0 || ex_style & !KNOWN_EX != 0 {
        return Err(refused(DpiSizeCase::Style.into()));
    }
    let signed = |value: u32| i32::try_from(value).map_err(|_| refused(DpiSizeCase::Dpi.into()));
    let widths = Widths {
        border: 1,
        dialog: DIALOG_FRAME,
        captioned: signed(captioned_frame(dpi, subsystem_major)?)?,
        sizing: signed(dpi.captioned_frame())?,
        caption: signed(dpi.caption())?,
        menu: signed(dpi.menu())?,
    };
    // WS_EX_DLGMODALFRAME は、題名の欄の無いウィンドウの枠を WS_DLGFRAME の枠にする。
    let framing = if ex_style & WS_EX_DLGMODALFRAME != 0 && style & WS_CAPTION != WS_CAPTION { style & !WS_CAPTION | WS_DLGFRAME } else { style };
    let mut insets = framed(framing, menu, widths);
    if ex_style & WS_EX_CLIENTEDGE != 0 {
        insets.edge = EDGE;
    }
    Ok(insets)
}

/// AdjustWindowRectExForDpi の借りる状態。
pub struct Framing<'a> {
    /// 実行ファイルの求める Windows の版の大きい番号。
    pub subsystem_major: u16,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `AdjustWindowRectExForDpi(RECT, 様式, メニューの有無, 拡張の様式, DPI)`。
///
/// # Errors
///
/// 読み書きできない番地か、測っていない DPI か様式か版。
pub fn adjust(mut framing: Framing<'_>, (rect, style, menu, ex_style, dpi): (Va, Flags, Bool32, Flags, Number)) -> Result<Answer, Halt> {
    if dpi.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let insets = frame(measured(dpi.0)?, framing.subsystem_major, (style, ex_style), menu.0 != 0)?;
    let bytes: [u8; 16] = framing.guest.read(rect)?;
    let (words, _) = bytes.as_chunks::<4>();
    let &[left, top, right, bottom] = words else { return Err(refused(DpiSizeCase::Size.into())) };
    let grown = insets.window(Rect { left: i32::from_le_bytes(left), top: i32::from_le_bytes(top), right: i32::from_le_bytes(right), bottom: i32::from_le_bytes(bottom) });
    let out: Vec<u8> = [grown.left, grown.top, grown.right, grown.bottom].iter().flat_map(|value| value.to_le_bytes()).collect();
    framing.guest.write(rect, &out)?;
    Ok(Answer::new(TRUE))
}

/// SystemParametersInfoW の 96 DPI の答え (DPI で替える欄の他はこれを使う)。
#[derive(Clone, Copy)]
pub struct Templates<'a> {
    /// NONCLIENTMETRICSW (cbSize を含む)。
    pub nonclient: &'a [u32],
    /// アイコンの題名の LOGFONTW。
    pub icon_title: &'a [u32],
    /// ICONMETRICSW (cbSize を含む)。
    pub icon: &'a [u32],
}

/// 書く構造の語の番目と値。
fn patched(template: &[u32], changes: &[(usize, u32)]) -> Vec<u8> {
    let mut words = template.to_vec();
    for &(at, value) in changes {
        if let Some(word) = words.get_mut(at) {
            *word = value;
        }
    }
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 字の高さ (lfHeight) の -12 ポイントをこの DPI にした値の語。
const fn font_height(pixels: u32) -> u32 {
    0u32.wrapping_sub(pixels)
}

/// NONCLIENTMETRICSW の DPI で替わる欄。
fn nonclient(dpi: Dpi) -> [(usize, u32); 15] {
    let font = font_height(dpi.scale(12));
    let caption_font = font_height(dpi.scale_stepped(12));
    let small = dpi.scale_stepped(22);
    let menu = dpi.scale_stepped(19);
    [
        (1, dpi.scale(1)),
        (2, dpi.scale_stepped(17)),
        (3, dpi.scale_stepped(17)),
        (4, dpi.caption_button()),
        (5, dpi.scale_stepped(22)),
        (6, caption_font),
        (29, small),
        (30, small),
        (31, font),
        (54, menu),
        (55, menu),
        (56, font),
        (79, font),
        (102, font),
        (125, dpi.scale_stepped(4)),
    ]
}

/// `SystemParametersInfoForDpi(操作, uiParam, pvParam, fWinIni, DPI)` の、0 でない DPI。
///
/// # Errors
///
/// 読み書きできない番地か、測っていない DPI か大きさ。
pub fn parameters(templates: Templates<'_>, mut guest: Guest<'_>, (action, param, out, dpi): (Flags, Number, Va, Number)) -> Result<Answer, Halt> {
    let (template, changes): (&[u32], Vec<(usize, u32)>) = match action.0 {
        NONCLIENT_METRICS => (templates.nonclient, Vec::new()),
        ICON_TITLE_FONT => (templates.icon_title, Vec::new()),
        ICON_METRICS => (templates.icon, Vec::new()),
        _ => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
    };
    let dpi = measured(dpi.0)?;
    let size = u32::try_from(template.len().saturating_mul(4)).map_err(|_| refused(DpiSizeCase::Size.into()))?;
    let asked = if action.0 == ICON_TITLE_FONT { param.0 } else { u32::from_le_bytes(guest.read(out)?) };
    if asked != size {
        return Err(refused(DpiSizeCase::Size.into()));
    }
    let mut changes = changes;
    match action.0 {
        NONCLIENT_METRICS => changes.extend(nonclient(dpi)),
        ICON_TITLE_FONT => changes.push((0, font_height(dpi.scale(12)))),
        _ => {
            let spacing = dpi.scale_stepped(75);
            changes.extend([(1, spacing), (2, spacing), (3, 1), (4, font_height(dpi.scale(12)))]);
        }
    }
    guest.write(out, &patched(template, &changes))?;
    Ok(Answer::new(TRUE))
}
