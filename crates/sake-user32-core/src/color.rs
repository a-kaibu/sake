//! user32 が描くのに使うシステムの色の名前と番号。色の値は GetSysColor の表で、`sake-user32` が持つ。

#[cfg(test)]
mod tests;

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
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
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
