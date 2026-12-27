//! ダイアログの様式のうち、枠の幅を決めるもの。

use super::Styles;

/// 題名の欄のあるダイアログの、枠の幅を決める様式。
///
/// # 契約
/// - 後: 様式は上の語だけ (下の語は DS_*)、拡張の様式は WS_EX_DLGMODALFRAME と WS_EX_CONTEXTHELP を除いたもの (どちらも題名の欄の
///   ある枠を変えない。guest/dlghelp.golden・guest/sheetpage.golden) @test(only_the_bits_that_shape_the_frame_are_kept)
#[must_use]
pub const fn framing(styles: Styles) -> Styles {
    Styles { style: styles.style & 0xFFFF_0000, ex_style: styles.ex_style & !0x0000_0401 }
}

/// 題名の欄の無いダイアログの、枠の幅を決める様式。
///
/// # 契約
/// - 後: 様式は上の語だけ (下の語は DS_*)、拡張の様式はそのまま @test(a_captionless_dialog_keeps_its_extended_style)
#[must_use]
pub const fn unframed(styles: Styles) -> Styles {
    Styles { style: styles.style & 0xFFFF_0000, ex_style: styles.ex_style }
}
