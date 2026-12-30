//! ツールチップ (tooltips_class32) の様式と、覚える値 (Windows 実機 guest/tooltip.golden)。
//!
//! - 重なるウィンドウとして作り始め、WM_NCCREATE で WS_POPUP にする: 題名の欄と WS_EX_WINDOWEDGE を外し、拡張様式に
//!   WS_EX_TOOLWINDOW と WS_EX_LAYERED を足す。大きさは重なるウィンドウの最小の追跡の大きさのまま残る。
//! - TTM_SETMAXTIPWIDTH は前の値を返す。始めは -1 (幅の上限が無い)。

use sake_save::Save;

pub mod calls;
#[cfg(test)]
mod tests;

/// WS_POPUP | WS_CLIPSIBLINGS。
const POPUP: u32 = 0x8400_0000;
/// WS_EX_TOOLWINDOW | WS_EX_LAYERED。
const TOOL_LAYERED: u32 = 0x0008_0080;
/// WS_CAPTION。
const CAPTION: u32 = 0x00C0_0000;
/// WS_EX_WINDOWEDGE。
const WINDOWEDGE: u32 = 0x0000_0100;

/// ツールチップのウィンドウの様式と拡張様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Styles {
    /// WS_*。
    pub style: u32,
    /// WS_EX_*。
    pub ex_style: u32,
}

/// 重なるウィンドウとして作っている様式 `given` のツールチップが持つ様式。
///
/// # 契約
/// - 後: 題名の欄と WS_EX_WINDOWEDGE を外し、上の二つずつを足して、他は残す @test(sake-comctl32-core::tooltip tooltip::tests::the_window_is_a_layered_tool_popup)
#[must_use]
pub const fn worn(given: Styles) -> Styles {
    Styles { style: given.style & !CAPTION | POPUP, ex_style: given.ex_style & !WINDOWEDGE | TOOL_LAYERED }
}

/// ツールチップが覚える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ToolTip {
    /// TTM_SETMAXTIPWIDTH の値。
    max_width: i32,
}

impl ToolTip {
    /// 作ったばかりのもの。
    ///
    /// # 契約
    /// - 後: 幅の上限が無い @test(sake-comctl32-core::tooltip tooltip::tests::each_width_is_answered_by_the_next)
    pub const NEW: Self = Self { max_width: -1 };

    /// 幅の上限を `width` にして、前の値を返す。
    ///
    /// # 契約
    /// - 後: 前の値 @test(sake-comctl32-core::tooltip tooltip::tests::each_width_is_answered_by_the_next)
    #[must_use]
    pub const fn limit(&mut self, width: i32) -> i32 {
        std::mem::replace(&mut self.max_width, width)
    }
}
