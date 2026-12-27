//! 窓の描き方の属性を置く `DwmSetWindowAttribute`。属性はデスクトップの合成が枠を描くときだけに使い、ゲストの描く面には現れないので、
//! ゲストから見えるのは結果だけ。番号・大きさ・ウィンドウごとの結果は CI の Windows で測った値 (guest/dwmattr.golden)。最後のエラーは変えない。

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, WinError};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, EnumNumber, Hwnd};
use sake::win::ctx::Ctx;
use sake_user32::{User, WindowTarget};

use super::Dwmapi;
use super::cases::DwmapiCase;

/// 属性の関数。
pub static APIS: [Api; 1] = [
    api!(Dwmapi, "DwmSetWindowAttribute", portable set_window_attribute),
];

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
/// 読む値のバイト数。
const VALUE_BYTES: usize = 4;
/// DWMWA_WINDOW_CORNER_PREFERENCE。
const CORNER_PREFERENCE: u32 = 33;
/// 角の丸め方として受け付ける最大の値。
const LAST_CORNER: u32 = 4;
/// DWMWA_USE_IMMERSIVE_DARK_MODE。
const DARK_MODE: u32 = 20;

/// 断る答え。最後のエラーは `None` なら変えない。
struct Refusal {
    result: u32,
    error: Option<WinError>,
}

/// DWMWA_CAPTION_BUTTON_BOUNDS より後の、値を置けない番号の一つ (子と無いウィンドウで最後のエラーが違う)。
const BOUNDS_ONLY: u32 = 15;
/// 最上位でないウィンドウのうち、ハンドルを見る前に断る番号の答え。`None` は E_HANDLE。
///
/// # 契約
/// - 後: 測った番号ごとの答え @test(sake::guests dwmattr::the_default_host_matches_windows)
const fn refusal_without_window(attribute: u32, target: WindowTarget) -> Option<Refusal> {
    let (result, error) = match attribute {
        BOUNDS_ONLY if matches!(target, WindowTarget::Missing) => (E_INVALIDARG, Some(WinError::INVALID_PARAMETER)),
        0 | 8 | BOUNDS_ONLY | 18 | 21..=32 | 37 => (E_INVALIDARG, None),
        5 | 9 | 40 => (TOO_SMALL, Some(WinError::INSUFFICIENT_BUFFER)),
        _ => return None,
    };
    Some(Refusal { result, error })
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

/// `DwmSetWindowAttribute(ウィンドウ, 番号, 値, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない値、測っていない番号 (40 より大きい) は `Unsupported`
/// - 後: NULL の値か 4 バイトより小さい値は E_INVALIDARG、他はウィンドウの種類と番号ごとの答え @test(sake::guests dwmattr::the_default_host_matches_windows) @test(sake::guests x64dwmattr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwmapi>, (Hwnd, EnumNumber, Va, DataLength)) -> Result<Reply, End>)]
fn set_window_attribute(ctx: &mut Ctx<'_, '_, Dwmapi>, (hwnd, attribute, value, size): (Hwnd, EnumNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "DwmSetWindowAttribute";
    if value.get() == 0 || size.0 < VALUE_SIZE {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if attribute.0 > MEASURED_LAST {
        return Err(unsupported(API, DwmapiCase::UnmeasuredAttribute));
    }
    let target = sake_user32::window_target(&ctx.on::<User>(), hwnd);
    let refused = match target {
        WindowTarget::TopLevel => {
            let bytes = abi::read_vec(ctx.process(), ctx.env(), value, VALUE_BYTES).or_unsupported(API, DwmapiCase::UnreadableValue)?;
            let value = match bytes[..] {
                [a, b, c, d] => u32::from_le_bytes([a, b, c, d]),
                _ => return Err(unsupported(API, DwmapiCase::UnreadableValue)),
            };
            refusal(attribute.0, value)
        }
        // デスクトップで測ったのはダークモードの枠 (20) だけ。
        WindowTarget::Desktop if attribute.0 != DARK_MODE => return Err(unsupported(API, DwmapiCase::UnmeasuredAttribute)),
        WindowTarget::Desktop | WindowTarget::Child | WindowTarget::Missing => Some(match refusal_without_window(attribute.0, target) {
            Some(refused) => refused,
            None => Refusal { result: E_HANDLE, error: Some(WinError::INVALID_HANDLE) },
        }),
    };
    let Some(Refusal { result, error }) = refused else { return Ok(Reply::Return(S_OK)) };
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(result))
}
