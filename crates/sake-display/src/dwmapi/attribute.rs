//! 窓の描き方の属性を置く `DwmSetWindowAttribute`。属性はデスクトップの合成が枠を描くときだけに使い、ゲストの描く面には現れないので、
//! ゲストから見えるのは結果だけ。番号・大きさ・ウィンドウごとの結果は CI の Windows で測った値 (guest/dwmattr.golden)。最後のエラーは変えない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, EnumNumber, Hwnd};
use sake::win::ctx::Ctx;
use sake_user32::User;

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
/// 実機で測った最後の番号。
const MEASURED_LAST: u32 = 40;

/// `DwmSetWindowAttribute(ウィンドウ, 番号, 値, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない値、測っていない番号 (40 より大きい) は `Unsupported`
/// - 後: 無いウィンドウは E_HANDLE、置ける番号に 4 バイトの値なら S_OK、他は E_INVALIDARG @test(sake::guests dwmattr::the_default_host_matches_windows) @test(sake::guests x64dwmattr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwmapi>, (Hwnd, EnumNumber, Va, DataLength)) -> Result<Reply, End>)]
fn set_window_attribute(ctx: &mut Ctx<'_, '_, Dwmapi>, (hwnd, attribute, value, size): (Hwnd, EnumNumber, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "DwmSetWindowAttribute";
    if !sake_user32::window_exists(&ctx.on::<User>(), hwnd)? {
        return Ok(Reply::Return(E_HANDLE));
    }
    if attribute.0 > MEASURED_LAST {
        return Err(unsupported(API, DwmapiCase::UnmeasuredAttribute));
    }
    if value.get() == 0 || size.0 != 4 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    abi::read_vec(ctx.process(), ctx.env(), value, 4).or_unsupported(API, DwmapiCase::UnreadableValue)?;
    match attribute.0 {
        2 | 3 | 4 | 6 | 7 | 8 | 10 | 11 | 12 | 16 | 17 | 19 | 20 | 33 | 34 | 35 | 36 | 38 => Ok(Reply::Return(S_OK)),
        _ => Ok(Reply::Return(E_INVALIDARG)),
    }
}
