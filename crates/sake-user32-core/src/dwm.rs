//! 窓の枠の描き方 (dwmapi の `DwmSetWindowAttribute`・`DwmGetColorizationColor`)。
//!
//! 置いた値は覚えて、`DwmGetWindowAttribute` が読み返す。ゲストの描く面の画素は変わらない。
//! 番号・大きさ・ウィンドウごとの結果は CI の Windows で測った値 (guest/dwmattr.golden)。色と不透明かどうかも、CI の Windows の既定の設定で
//! 測った値 (guest/dwmcolor.golden)。成功は最後のエラーを変えない。

mod get;
mod settings;
#[cfg(test)]
mod tests;

pub use get::{get_window_attribute, is_composition_enabled};
pub use settings::{def_window_proc, enable_blur, enable_composition, extend_frame, flush, invalidate_iconic};

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{DataLength, EnumNumber, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::restyle::WS_CHILD;
use crate::window::DESKTOP;
use crate::windows::Windows;

sake_core::cases! {
    /// dwmapi の、扱わない使い方。
    DwmapiCase {
        UnwritableReceiver = "書けない受け取り先",
        UnreadableValue = "読めない属性の値",
        UnmeasuredAttribute = "実機で測っていない番号の属性",
        UnmeasuredPolicy = "実機で測っていない枠の描き方の指定",
        UnmeasuredFrame = "実機で測っていない形の窓の枠",
        UnmeasuredMessage = "実機で測っていないメッセージの DwmDefWindowProc",
    }
}

/// プロセスの合成の指定と、最初の一回だけ最後のエラーを 0 にする関数を呼んだか。
#[derive(Debug, Default, Save)]
pub struct Composition {
    /// ウィンドウと番号ごとに置けた値。
    attributes: BTreeMap<(Hwnd, u32), u32>,
    /// NULL の `DwmIsCompositionEnabled` を呼んだ。
    refused_null: bool,
    /// 番号 0 の `DwmGetWindowAttribute` を呼んだ。
    refused_zero: bool,
    /// `DwmExtendFrameIntoClientArea` が成功した。
    extended: bool,
}

impl Composition {
    /// ウィンドウ `hwnd` の番号 `attribute` に置いた値。
    fn attribute(&self, hwnd: Hwnd, attribute: u32) -> Option<u32> {
        self.attributes.get(&(hwnd, attribute)).copied()
    }
}

/// DWMWA_NCRENDERING_POLICY と DWMWA_CLOAK。
const NC_POLICY: u32 = 2;
const CLOAK: u32 = 13;

/// 窓の枠の関数の触る所。
pub struct Framed<'a> {
    /// 合成の指定。
    pub composition: &'a mut Composition,
    /// ウィンドウの表。
    pub windows: &'a mut Windows,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 最初の一回だけ最後のエラーを 0 にする答え。
const fn once(seen: &mut bool, value: u32) -> Answer {
    if core::mem::replace(seen, true) { Answer::new(value) } else { Answer::fail(WinError::SUCCESS, value) }
}

/// ウィンドウのハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// ゲストの作った最上位のウィンドウ。
    TopLevel,
    /// ゲストの作った子のウィンドウ。
    Child,
    /// デスクトップ。
    Desktop,
    /// ゲストの作ったウィンドウの表に無い。
    Missing,
}

/// `hwnd` が指すもの。
fn target(windows: &Windows, hwnd: Hwnd) -> Target {
    match windows.get(&hwnd) {
        Some(window) if window.style & WS_CHILD != 0 => Target::Child,
        Some(_) => Target::TopLevel,
        None if hwnd.0 == DESKTOP => Target::Desktop,
        None => Target::Missing,
    }
}

/// S_OK。
const S_OK: u32 = 0;
/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。
const TOO_SMALL: u32 = 0x8007_007a;
/// 実機で測った最後の番号。
const MEASURED_LAST: u32 = 40;
/// 値の大きさの下限 (DWORD)。
const VALUE_SIZE: u32 = 4;
/// DWMWA_WINDOW_CORNER_PREFERENCE。
const CORNER_PREFERENCE: u32 = 33;
/// 角の丸め方として受け付ける最大の値。
const LAST_CORNER: u32 = 4;
/// DWMWA_USE_IMMERSIVE_DARK_MODE。
const DARK_MODE: u32 = 20;

/// 既定の設定の窓の色 (0xAARRGGBB)。
const COLOR: u32 = 0xe300_6fc4;
/// 既定の設定では不透明に混ぜる (TRUE)。
const OPAQUE_BLEND: u32 = 1;

/// 断る答え。最後のエラーは `None` なら変えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Refusal {
    result: u32,
    error: Option<WinError>,
}

/// DWMWA_CAPTION_BUTTON_BOUNDS より後の、値を置けない番号の一つ (子と無いウィンドウで最後のエラーが違う)。
const BOUNDS_ONLY: u32 = 15;
/// 最上位でないウィンドウの答え。ハンドルを見る前に断らない番号は E_HANDLE。
///
/// # 契約
/// - 後: 測った番号ごとの答え @test(sake::guests dwmattr::the_default_host_matches_windows)
const fn refusal_without_window(attribute: u32, target: Target) -> Refusal {
    let (result, error) = match attribute {
        BOUNDS_ONLY if matches!(target, Target::Missing) => (E_INVALIDARG, Some(WinError::INVALID_PARAMETER)),
        0 | 8 | BOUNDS_ONLY | 18 | 21..=32 | 37 => (E_INVALIDARG, None),
        5 | 9 | 40 => (TOO_SMALL, Some(WinError::INSUFFICIENT_BUFFER)),
        _ => (E_HANDLE, Some(WinError::INVALID_HANDLE)),
    };
    Refusal { result, error }
}

/// 番号 `attribute` を最上位のウィンドウに値 `value` で置くときの答え。`None` は S_OK。
///
/// # 契約
/// - 後: 測った番号ごとの答え @test(sake::guests dwmattr::the_default_host_matches_windows)
const fn refusal(attribute: u32, value: u32) -> Option<Refusal> {
    let (result, error) = match attribute {
        CORNER_PREFERENCE if value > LAST_CORNER => (E_INVALIDARG, Some(WinError::INVALID_PARAMETER)),
        2 | 3 | 4 | 6 | 7 | 10 | 11 | 12 | 13 | 16 | 17 | 19 | 20 | 33 | 34 | 35 | 36 | 38 | 39 => return None,
        0 => (E_INVALIDARG, Some(WinError::SUCCESS)),
        1 | 14 => (E_INVALIDARG, Some(WinError::INVALID_PARAMETER)),
        5 | 9 | 40 => (TOO_SMALL, Some(WinError::INSUFFICIENT_BUFFER)),
        _ => (E_INVALIDARG, None),
    };
    Some(Refusal { result, error })
}

fn refused(case: DwmapiCase) -> Halt {
    Halt::Refused(case.into())
}

/// `DwmSetWindowAttribute(ウィンドウ, 番号, 値, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない値、測っていない番号 (40 より大きい)、デスクトップの 20 の他の番号
/// - 後: NULL の値か 4 バイトより小さい値は E_INVALIDARG、他はウィンドウの種類と番号ごとの答え @test(the_arguments_are_checked_before_the_window) @test(sake::guests dwmattr::the_default_host_matches_windows) @test(sake::guests x64dwmattr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_window_attribute(mut view: Framed<'_>, (hwnd, attribute, value, size): (Hwnd, EnumNumber, Va, DataLength)) -> Result<Answer, Halt> {
    if value.get() == 0 || size.0 < VALUE_SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if attribute.0 > MEASURED_LAST {
        return Err(refused(DwmapiCase::UnmeasuredAttribute));
    }
    let target = target(view.windows, hwnd);
    let given = match target {
        Target::TopLevel => u32::from_le_bytes(refuse_fault(view.guest.read(value), DwmapiCase::UnreadableValue)?),
        Target::Child | Target::Desktop | Target::Missing => 0,
    };
    let answer = match target {
        Target::TopLevel => refusal(attribute.0, given),
        // デスクトップで測ったのはダークモードの枠 (20) だけ。
        Target::Desktop if attribute.0 != DARK_MODE => return Err(refused(DwmapiCase::UnmeasuredAttribute)),
        Target::Desktop | Target::Child | Target::Missing => Some(refusal_without_window(attribute.0, target)),
    };
    if answer.is_none() && target == Target::TopLevel {
        if attribute.0 == CLOAK {
            view.windows.set_cloaked(hwnd, given != 0);
        } else {
            view.composition.attributes.insert((hwnd, attribute.0), given);
        }
    }
    Ok(match answer {
        None => Answer::new(S_OK),
        Some(Refusal { result, error: None }) => Answer::new(result),
        Some(Refusal { result, error: Some(error) }) => Answer::fail(error, result),
    })
}

/// `DwmGetColorizationColor(色, 不透明か)`。
///
/// # 契約
/// - 拒む: 書けない受け取り先
/// - 後: どちらかが NULL なら何も書かずに E_INVALIDARG、他は色と TRUE を書いて S_OK @test(both_receivers_are_needed) @test(sake::guests dwmcolor::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_colorization_color(mut guest: Guest<'_>, (color, opaque): (Va, Va)) -> Result<Answer, Halt> {
    if color.get() == 0 || opaque.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    for (out, value) in [(color, COLOR), (opaque, OPAQUE_BLEND)] {
        refuse_fault(guest.write_words(out, &[value]), DwmapiCase::UnwritableReceiver)?;
    }
    Ok(Answer::new(S_OK))
}
