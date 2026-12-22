//! システムの色 (user32 の `GetSysColor`)。表は Windows 実機の guest/dcstate.golden から build.rs が作る。

use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::gdi32::surface::Rgb;

include!(concat!(env!("OUT_DIR"), "/syscolor_table.rs"));

/// システムの色の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "GetSysColor", get_sys_color),
];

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

/// クラスのブラシ `brush` がシステムの色の番号 + 1 なら、その番号と色。
///
/// # 契約
/// - 拒む: 0 か、表の大きさを超える値 (ブラシのハンドル) なら `None`
/// - 後: `brush` - 1 の番号と、GetSysColor と同じ色 @kani(user_class_brush_numbers) @test(sake::guests dlgstart::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<(u8, Rgb)>)]
pub fn numbered(brush: u32) -> Option<(u8, Rgb)> {
    let index = u8::try_from(brush.checked_sub(1)?).ok()?;
    let [red, green, blue, _] = SYSTEM_COLORS.get(usize::from(index))?.to_le_bytes();
    Some((index, Rgb { red, green, blue }))
}
