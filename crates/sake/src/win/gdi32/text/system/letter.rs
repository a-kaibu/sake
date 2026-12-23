//! 機械のフォントで描く一文字: 文字かグリフの番号。

use super::{Sized, SystemError};

/// 文字列の一文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdi32::text) enum Letter {
    /// Unicode の符号位置。
    Code(u32),
    /// 面のグリフの番号 (ETO_GLYPH_INDEX)。
    Glyph(u16),
}

impl Sized<'_> {
    /// 描く一文字のグリフの番号と送り幅。
    ///
    /// # 契約
    /// - 拒む: [`Sized::placed`]・[`Sized::stepped`] の拒むもの。MS Shell Dlg 2 のグリフの番号は Tahoma の番号なので、面に無く `Unmeasured`
    /// - 後: 文字なら [`Sized::placed`]、番号ならその番号 (面に無い番号は 0) と [`Sized::stepped`] @test(sake::guests textoutg::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Letter) -> Result<(u16, i32), SystemError>)]
    pub(super) fn lettered(&self, letter: Letter) -> Result<(u16, i32), SystemError> {
        match letter {
            Letter::Code(code) => self.placed(code),
            Letter::Glyph(_) if self.shell.is_some() => Err(SystemError::Unmeasured),
            Letter::Glyph(glyph) => {
                let glyph = if glyph < self.face.glyph_count { glyph } else { 0 };
                Ok((glyph, self.stepped(glyph, None)?))
            }
        }
    }
}
