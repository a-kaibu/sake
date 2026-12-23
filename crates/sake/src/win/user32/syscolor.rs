//! システムの色 (user32 の `GetSysColor`)。表は Windows 実機の guest/dcstate.golden から build.rs が作る。

#[cfg(kani)]
mod proofs;

use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::gdi32::surface::Rgb;

include!(concat!(env!("OUT_DIR"), "/syscolor_table.rs"));

/// システムの色の番号 `index` の色。
///
/// # 契約
/// - 後: 表の中の番号は GetSysColor の答えの赤・緑・青、外は黒 @test(sake::guests dcstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表の外は黒)
#[must_use]
#[flux_rs::spec(fn(u8) -> Rgb)]
pub(in crate::win) fn system_color(index: u8) -> Rgb {
    let [red, green, blue, _] = SYSTEM_COLORS.get(usize::from(index)).copied().unwrap_or(0).to_le_bytes();
    Rgb { red, green, blue }
}

/// システムの色の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "GetSysColor", get_sys_color),
    api!(User32, "GetSysColorBrush", get_sys_color_brush),
];

/// # 契約
/// - 拒む: なし
/// - 後: 表の番号なら、その色の、番号ごとに同じ消えないブラシ。表の外 (負も) は NULL。最後のエラーは変えない @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_sys_color_brush(ctx: &mut Ctx<'_, '_, User>, (index,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(known(index).map_or(0, |index| super::needs::system_brush(ctx, index))))
}

/// ゲストの色の番号 `index` のうち、表にあるもの。
///
/// # 契約
/// - 拒む: 表の外 (負も) は `None`
/// - 後: 表の番号はそのまま @kani(user_system_color_index)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u8>)]
fn known(index: u32) -> Option<u8> {
    match u8::try_from(index) {
        Ok(index) if usize::from(index) < SYSTEM_COLORS.len() => Some(index),
        Ok(_) | Err(_) => None,
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 表の番号なら測った色を返して最後のエラーは変えない。表の外 (負も) は ERROR_INVALID_PARAMETER で 0 @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_sys_color(ctx: &mut Ctx<'_, '_, User>, (index,): (u32,)) -> Result<Reply, End> {
    match usize::try_from(index).ok().and_then(|index| SYSTEM_COLORS.get(index)) {
        Some(&color) => Ok(Reply::Return(color)),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// user32 が描くのに使うシステムの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// COLOR_WINDOW。
    Window,
    /// COLOR_WINDOWFRAME。
    WindowFrame,
    /// COLOR_WINDOWTEXT。
    WindowText,
    /// COLOR_HIGHLIGHT。
    Highlight,
    /// COLOR_HIGHLIGHTTEXT。
    HighlightText,
    /// COLOR_3DFACE。
    Face3d,
    /// COLOR_3DSHADOW。
    Shadow3d,
    /// COLOR_GRAYTEXT。
    GrayText,
    /// COLOR_BTNTEXT。
    ButtonText,
    /// COLOR_3DHILIGHT。
    Hilight3d,
    /// COLOR_3DDKSHADOW。
    DarkShadow3d,
    /// COLOR_3DLIGHT。
    Light3d,
}

impl Color {
    /// GetSysColor の番号。
    ///
    /// # 契約
    /// - 後: winuser.h の COLOR_* の番号 (表の中) @kani(user_colors_are_in_the_table)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ (証明 user_colors_are_in_the_table が範囲を確かめる)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8)]
    pub const fn index(self) -> u8 {
        match self {
            Self::Window => 5,
            Self::WindowFrame => 6,
            Self::WindowText => 8,
            Self::Highlight => 13,
            Self::HighlightText => 14,
            Self::Face3d => 15,
            Self::Shadow3d => 16,
            Self::GrayText => 17,
            Self::ButtonText => 18,
            Self::Hilight3d => 20,
            Self::DarkShadow3d => 21,
            Self::Light3d => 22,
        }
    }
}

/// システムの色 `color` の値 (GetSysColor と同じ)。
///
/// # 契約
/// - 後: 表のその番号の色 @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_colors_are_in_the_table)
#[must_use]
pub fn rgb(color: Color) -> Rgb {
    let [red, green, blue, _] = SYSTEM_COLORS.get(usize::from(color.index())).copied().unwrap_or(0).to_le_bytes();
    Rgb { red, green, blue }
}

/// クラスの 0 でないブラシ `background` の表すもの。
///
/// # 契約
/// - 後: システムの色の番号 + 1 (1 から色の表の長さまで) ならその色、他はブラシのハンドル @kani(user_class_brush) @test(sake::guests othershow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> crate::win::gdi32::ClassBrush)]
pub(super) fn class_brush(background: u32) -> crate::win::gdi32::ClassBrush {
    use crate::win::gdi32::ClassBrush;
    let index = background.checked_sub(1).and_then(|index| u8::try_from(index).ok()).filter(|index| usize::from(*index) < SYSTEM_COLORS.len());
    index.map_or(ClassBrush::Handle(background), |index| ClassBrush::Color(system_color(index)))
}
