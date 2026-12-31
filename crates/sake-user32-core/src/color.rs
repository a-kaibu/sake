//! user32 が描くのに使うシステムの色の名前と番号。色の値は GetSysColor の表。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

include!(concat!(env!("OUT_DIR"), "/syscolor_table.rs"));

/// ゲストの色の番号 `index` のうち、表にあるもの。
///
/// # 契約
/// - 拒む: 表の外 (負も) は `None`
/// - 後: 表の番号はそのまま @kani(user_system_color_index)
#[must_use]
pub fn known(index: u32) -> Option<u8> {
    match u8::try_from(index) {
        Ok(index) if usize::from(index) < SYSTEM_COLORS.len() => Some(index),
        Ok(_) | Err(_) => None,
    }
}

/// `GetSysColor(番号)`。
///
/// # 契約
/// - 後: 表の番号なら測った色を返して最後のエラーは変えない。表の外 (負も) は ERROR_INVALID_PARAMETER で 0 @test(only_table_numbers_have_colors) @test(sake::guests dcstate::the_default_host_matches_windows)
pub fn get_sys_color((): (), (index,): (Index,)) -> Result<Answer, Halt> {
    Ok(match known(index.0).and_then(|index| SYSTEM_COLORS.get(usize::from(index))) {
        Some(&color) => Answer::new(color),
        None => Answer::fail(WinError::INVALID_PARAMETER, 0),
    })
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
    /// - 後: winuser.h の COLOR_* の番号 (表の中) @test(every_color_has_its_own_number)
    #[must_use]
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

/// GetSysColorBrush が作るか引く、システムの色の番号ごとに同じ消えないブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemBrush(pub u8);

impl Ask for SystemBrush {
    type Reply = u32;
}

/// `GetSysColorBrush`。表の番号ならその色のブラシ、表の外 (負も) は NULL。最後のエラーは変えない。
pub struct GetSysColorBrush;

impl Operation for GetSysColorBrush {
    type Args = (Index,);
    type State<'a> = ();
    type Ask = SystemBrush;
    type Next = ();

    fn start((): (), (index,): (Index,)) -> Result<Step<SystemBrush, ()>, Halt> {
        Ok(match known(index.0) {
            Some(index) => Step::Ask(SystemBrush(index), ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume((): (), (): (), brush: u32) -> Result<Step<SystemBrush, ()>, Halt> {
        Ok(Step::Done(Answer::new(brush)))
    }
}
