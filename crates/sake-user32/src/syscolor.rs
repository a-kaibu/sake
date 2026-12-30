//! システムの色 (user32 の `GetSysColor`)。処理と表は [`sake_user32_core::color`]。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake::win::args::Index;
use sake::win::ctx::Ctx;
use crate::User;
use sake::end::End;
use sake::win::api::Api;
use sake::win::Reply;
use sake_gdi32::surface::Rgb;

pub(crate) use sake_user32_core::color::SYSTEM_COLORS;
use sake_user32_core::color::{get_sys_color, known};

/// システムの色の番号 `index` の色。
///
/// # 契約
/// - 後: 表の中の番号は GetSysColor の答えの赤・緑・青、外は黒 @test(sake::guests dcstate::the_default_host_matches_windows)
#[must_use]
pub fn system_color(index: u8) -> Rgb {
    let [red, green, blue, _] = SYSTEM_COLORS.get(usize::from(index)).copied().absent(Absent::PastEnd, 0).to_le_bytes();
    Rgb { red, green, blue }
}

/// システムの色の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "GetSysColor", pure(crate::desktop::nothing) get_sys_color, crate::frame::FirstUse::BOTH),
    row!(User32, "GetSysColorBrush", portable get_sys_color_brush),
];

/// # 契約
/// - 後: 表の番号なら、その色の、番号ごとに同じ消えないブラシ。表の外 (負も) は NULL。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Index,)) -> Result<Reply, End>)]
fn get_sys_color_brush(ctx: &mut Ctx<'_, '_, User>, (index,): (Index,)) -> Result<Reply, End> {
    Ok(Reply::Return(known(index.0).map(|index| super::needs::system_brush(ctx, index)).absent(Absent::NotFound, 0)))
}

pub use sake_user32_core::color::Color;

/// システムの色 `color` の値 (GetSysColor と同じ)。
///
/// # 契約
/// - 後: 表のその番号の色 @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_colors_are_in_the_table)
#[must_use]
pub fn rgb(color: Color) -> Rgb {
    let [red, green, blue, _] = SYSTEM_COLORS.get(usize::from(color.index())).copied().absent(Absent::PastEnd, 0).to_le_bytes();
    Rgb { red, green, blue }
}

/// クラスの 0 でないブラシ `background` の表すもの。
///
/// # 契約
/// - 後: システムの色の番号 + 1 (1 から色の表の長さまで) ならその色、他はブラシのハンドル @kani(user_class_brush) @test(sake::guests othershow::the_default_host_matches_windows)
pub(super) fn class_brush(background: u32) -> sake_gdi32::ClassBrush {
    use sake_gdi32::ClassBrush;
    let index = background.checked_sub(1).and_then(|index| u8::try_from(index).ok()).filter(|index| usize::from(*index) < SYSTEM_COLORS.len());
    index.map(|index| ClassBrush::Color(system_color(index))).absent(Absent::OutOfRange, ClassBrush::Handle(background))
}
