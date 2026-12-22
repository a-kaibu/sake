//! 日本語版 Windows のシェルのダイアログの書体 MS Shell Dlg 2: 行と英字の寸法は Tahoma、日本語の字はつないだ MS UI Gothic。
//!
//! Tahoma は sake の機械のフォントに無いので、字の像は MS UI Gothic の面から引き、寸法と英字の送り幅は日本語版 Windows 実機
//! (808 の PC の、em の 8 から 32 画素と行の 10 から 39 画素) の出力 guest/shelldlg.ja-golden から作った表 (build/shellfont.rs) を使う。行の寸法を MS UI Gothic で
//! 代えると、ダイアログの基準の単位が変わり、体験版 4907 の起動メニューが 176 でなく 149 画素の高さになる。

use super::SystemError;

/// 大きさと太さを決めた MS Shell Dlg 2 の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdi32) struct ShellFont {
    /// 論理フォントの高さ (lfHeight)。
    asked: i32,
    /// tmAscent。
    pub(super) ascent: i32,
    /// tmDescent。
    pub(super) descent: i32,
    /// tmInternalLeading。
    pub(super) internal: i32,
    /// tmAveCharWidth。
    pub(super) average: i32,
    /// tmMaxCharWidth。
    pub(super) maximum: i32,
    /// つないだ MS UI Gothic の字の em の画素の数 (頼んだ大きさと違うことがある)。
    pub(super) linked: u32,
    /// 0x20 から 0x7E の文字の送り幅。
    ascii: [u8; 95],
}

include!(concat!(env!("OUT_DIR"), "/shell_font_table.rs"));

impl ShellFont {
    /// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar。
    pub(super) const CHARS: [u8; 4] = SHELL_CHARS;
    /// tmPitchAndFamily。
    pub(super) const PITCH: u8 = SHELL_PITCH;

    /// 論理フォントの高さ `height` (lfHeight) の、太字 `bold` の寸法。
    ///
    /// # 契約
    /// - 拒む: 測っていない高さなら `Unmeasured`
    /// - 後: その高さで実機が答えた寸法 (正の高さは em が画素の整数にならず、負の高さの寸法と一致しない) @test(sake::guests shelldlg_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 高さはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(i32, bool) -> Result<&ShellFont, SystemError>)]
    pub(super) fn of(height: i32, bold: bool) -> Result<&'static ShellFont, SystemError> {
        let [plain, thick] = SHELL_FONTS.iter().find(|[plain, _]| plain.asked == height).ok_or(SystemError::Unmeasured)?;
        Ok(if bold { thick } else { plain })
    }

    /// Tahoma の文字 `code` (Unicode の符号位置) の送り幅。
    ///
    /// # 契約
    /// - 拒む: 0x20 から 0x7E の外は Tahoma から引かないので `None`
    /// - 後: 測った送り幅 @kani(gdi_shell_letter) @test(sake::guests shelldlg_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<i32>)]
    pub(super) fn letter(&self, code: u32) -> Option<i32> {
        let at = code.checked_sub(0x20)?;
        self.ascii.get(crate::guest::host_len(at)).map(|&width| i32::from(width))
    }
}
