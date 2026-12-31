//! 文章の字の幅と、行への割り付け。

use super::*;

impl Text<'_> {
    /// 字を足すだけの測り方の答え。
    ///
    /// # 契約
    /// - 拒む: 面に無い字があれば `AbsentGlyph`、印の他に字が無ければ `MarkedLine`。行に割り付ける文章なら `Ok(None)`
    /// - 後: [`Ruler::sum`] の答えと、字ごとの [`Ruler::summed`] の幅 @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) fn summed(&self) -> Result<Option<(Size, Vec<i32>)>, GdiplusCase> {
        let simple = |sign: &Sign| match sign {
            Sign::Plain(unit) => traits_of(*unit).is_some_and(|traits| traits.simple),
            Sign::Held | Sign::Mark => true,
        };
        if self.has(ALWAYS_LAID) || !self.signs.iter().all(simple) {
            return Ok(None);
        }
        if self.signs.iter().all(|sign| *sign == Sign::Mark) {
            return Err(GdiplusCase::MarkedLine);
        }
        let mut widths = Vec::new();
        for sign in self.signs {
            widths.push(match sign {
                Sign::Plain(unit) => self.ruler.summed(self.advance(*unit)?),
                Sign::Held => self.ruler.summed(self.advance(SPACE)?),
                Sign::Mark => 0,
            });
        }
        let blanks = self.signs.iter().rev().take_while(|sign| matches!(sign, Sign::Plain(SPACE) | Sign::Held)).count();
        let blanks = if self.has(TRAILING) { 0 } else { blanks };
        let fitting = !self.has(NO_WRAP) || self.format.trimming != 0;
        Ok(self.ruler.sum(&widths, blanks, self.place, fitting).map(|size| (size, widths)))
    }

    /// 行に割り付ける一字。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`、測っていない字なら `UnmeasuredLetter`、幅が 32 ビットに入らなければ `OversizedText`
    /// - 後: 改行しない空白の幅は、空白の幅 @test(sake::guests gdiplay::the_default_host_matches_windows)
    pub(super) fn letter(&self, sign: Sign) -> Result<Letter, GdiplusCase> {
        let (role, drawn) = match sign {
            Sign::Mark => (Role::Mark, None),
            Sign::Held => (Role::Held, Some(SPACE)),
            Sign::Plain(0x09) => (Role::Tab, None),
            Sign::Plain(0x0a) => (Role::Feed, None),
            Sign::Plain(0x0d) => (Role::Hidden, None),
            Sign::Plain(unit) => {
                let kind = traits_of(unit).and_then(|traits| traits.kind).ok_or(GdiplusCase::UnmeasuredLetter)?;
                (if kind == Kind::Space { Role::Space } else { Role::Ink(kind) }, Some(if unit == GLUE { SPACE } else { unit }))
            }
        };
        let advance = match drawn {
            // 空白は、輪郭の無いグリフでも太字の分だけ広がる。
            Some(SPACE) => Some(Advance { bold: self.bold, ..self.advance(SPACE)? }),
            Some(unit) => Some(self.advance(unit)?),
            None => None,
        };
        let of = |tracked| advance.map(|advance| self.laid(advance, tracked)).absent(Absent::NotFound, Ok(0));
        Ok(Letter { role, advance: of(true)?, untracked: of(false)?, separator: sign == Sign::Plain(SEPARATOR) })
    }

    /// 送り幅 `width` の、行に割り付ける測り方の幅。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに入らなければ `OversizedText`
    /// - 後: [`Ruler::laid`] の幅 @test(sake::guests gdipsize::the_default_host_matches_windows)
    pub(super) fn laid(&self, width: Advance, tracked: bool) -> Result<i64, GdiplusCase> {
        let laid = self.ruler.laid(width, tracked);
        if laid < 0 { Err(GdiplusCase::OversizedText) } else { Ok(laid) }
    }

    /// 字 `unit` の、行に割り付ける送り幅と、字の間を広げない送り幅。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`、[`Text::laid`] の拒むもの
    /// - 後: [`Text::laid`] の幅 @test(sake::guests gdipdot::the_default_host_matches_windows)
    pub(super) fn piece(&self, unit: u16) -> Result<(i64, i64), GdiplusCase> {
        let width = self.advance(unit)?;
        Ok((self.laid(width, true)?, self.laid(width, false)?))
    }

    /// 削った所に置く点。
    ///
    /// # 契約
    /// - 拒む: 書体に `…` も `.` も無ければ `AbsentGlyph`、[`Text::laid`] の拒むもの
    /// - 後: `…` が一つ、無ければ `.` が三つ @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    pub(super) fn dots(&self) -> Result<Dots, GdiplusCase> {
        let (pieces, count, width) = match self.advance(ELLIPSIS) {
            Ok(width) => (1, 1, width),
            Err(_) => (3, 3, self.advance(STOP)?),
        };
        let of = |tracked| self.laid(width, tracked).map(|width| Repeated { width, count }.total());
        Ok(Dots { pieces, plain: of(false)?, tracked: of(true)? })
    }

    /// タブの位置。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに入らなければ `OversizedText`
    /// - 後: 始めの幅と間隔を足した位置を、行に割り付ける細かさに丸めた位置 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    pub(super) fn tabs(&self) -> Result<Tabs, GdiplusCase> {
        self.ruler.stops(self.format.first_stop, &self.format.stops).ok_or(GdiplusCase::OversizedText)
    }

    /// 行に割り付ける測り方の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない字・書体に無い字・測っていない削り方・大き過ぎる長さなら、その場合
    /// - 後: [`sake_gdiplus_rules::text::layout::arrange`] の割り付けの [`Ruler::boxed`] の答えと、入った行 @test(sake::guests gdiplay::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    pub(super) fn arranged(&self) -> Result<(Size, Laid), GdiplusCase> {
        let [_, _, width, height] = self.place.rect;
        let limit = match self.ruler.room(width) {
            Room::Free => None,
            Room::Of(limit) => Some(limit),
            Room::Nothing => return self.ruler.boxed(None, self.place).map(|size| (size, Laid::default())).ok_or(GdiplusCase::OversizedText),
        };
        let mut letters = Vec::new();
        for sign in self.signs {
            letters.push(self.letter(*sign)?);
        }
        let trimming = match self.format.trimming {
            0 => Trimming::None,
            1 => Trimming::Character,
            2 => Trimming::Word,
            3 => Trimming::EllipsisCharacter,
            4 => Trimming::EllipsisWord,
            _ => Trimming::EllipsisPath,
        };
        let rows = match trimming {
            _ if self.has(LINE_LIMIT) => Rows::Whole,
            Trimming::None => Rows::Any,
            Trimming::Character | Trimming::Word | Trimming::EllipsisCharacter | Trimming::EllipsisWord | Trimming::EllipsisPath => Rows::Quarter,
        };
        let newline = self.advance(PILCROW).ok().or(self.glyph(0)).ok_or(GdiplusCase::AbsentGlyph)?;
        let asked = Asked {
            limit,
            wraps: !self.has(NO_WRAP),
            rows: self.ruler.rows(height, rows),
            trimming,
            trailing: self.has(TRAILING),
            newline: self.laid(newline, true)?,
            dots: self.dots()?,
            tabs: self.tabs()?,
        };
        let (fit, lines) = sake_gdiplus_rules::text::layout::arrange(&letters, &asked).map_err(|untold| match untold {
            Untold::Marked => GdiplusCase::MarkedLine,
            Untold::Trailing => GdiplusCase::TrailingTrim,
            Untold::Narrow => GdiplusCase::NarrowTrim,
            Untold::Path => GdiplusCase::PathTrim,
        })?;
        let size = self.ruler.boxed(Some(fit), self.place).ok_or(GdiplusCase::OversizedText)?;
        Ok((size, Laid { letters, tabs: asked.tabs, lines }))
    }
}
