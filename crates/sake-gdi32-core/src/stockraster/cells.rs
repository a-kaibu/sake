//! 文字列の中の字と、字ごとの送り幅。

use super::*;

/// 文字列の中の一つの字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell<'a> {
    /// フォントが自分で持つ字。
    Own(&'a Letter),
    /// つないだ MS ゴシックから描く、2 バイトの字。
    Linked(u16),
    /// Windows がつないだ別のフォントから描く、幅だけの分かる字。
    Elsewhere,
    /// 幅も点も無い字。
    Nothing,
}

impl Raster {
    /// 1 バイトの字 `byte`。
    ///
    /// # 契約
    /// - 拒む: Windows が測っていない別のフォントから描く字のうち、表に無い制御文字なら `ControlCharacter`
    /// - 後: 表の字。日本語のフォントの、既定の字の 0x80 は [`Cell::Elsewhere`] @test(sake::guests japan::gditext::the_japanese_host_matches_windows)。西欧の文字集合の 1252 に文字の無いバイトは幅の無い字 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    fn single(&self, byte: u8) -> Result<Cell<'_>, Gdi32Case> {
        let [first, _, default, .., charset] = self.tail;
        if byte.is_ascii_control() && byte < first && charset != OEM_CHARSET {
            return Err(Gdi32Case::ControlCharacter);
        }
        if self.doubles() && byte == 0x80 && default == byte {
            return Ok(Cell::Elsewhere);
        }
        if charset == ANSI_CHARSET && matches!(byte, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
            return Ok(Cell::Nothing);
        }
        self.letter(byte).map(Cell::Own).ok_or(Gdi32Case::UnmeasuredCharacter)
    }

    /// 長さを測る文字列 `text` の、字ごとの (送り幅、バイト数)。`apart` は文字の間隔が 0 でないか。
    ///
    /// # 契約
    /// - 拒む: [`cells`](Self::cells) の拒む字。1252 の SYSTEM_FONT で間隔が 0 でなければ拒まない
    /// - 後: 1252 の SYSTEM_FONT で間隔が 0 でなければ、全てのバイトの表の幅。他は [`Cell::step`] @test(sake::guests westfont::the_default_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows)
    pub fn steps(&self, text: &[u8], apart: bool) -> Result<Vec<(i64, usize)>, Gdi32Case> {
        if apart && self.is_western_system() {
            return text.iter().map(|byte| Ok((i64::from(self.letter(*byte).ok_or(Gdi32Case::UnmeasuredCharacter)?.width), 1))).collect();
        }
        Ok(self.cells(text)?.into_iter().map(|(cell, bytes)| (cell.step(), bytes)).collect())
    }

    /// 長さを測る UTF-16 の文字列の単位 `unit` の送り幅。`apart` は文字の間隔が 0 でないか。
    ///
    /// # 契約
    /// - 拒む: 1252 の SYSTEM_FONT の他は `UnmeasuredSystemFont`、255 より先の単位と、間隔が 0 のときのフォントに無い単位 (0x00-0x1F・0x80-0x9F) は `UnmeasuredCharacter`
    /// - 後: 同じ番号のバイトの表の幅 @test(sake::guests westfont::the_default_host_matches_windows)
    pub fn unit_step(&self, unit: u16, apart: bool) -> Result<i64, Gdi32Case> {
        if !self.is_western_system() {
            return Err(Gdi32Case::UnmeasuredSystemFont);
        }
        let byte = u8::try_from(unit).ok().filter(|byte| apart || matches!(byte, 0x20..=0x7F | 0xA0..=0xFF)).ok_or(Gdi32Case::UnmeasuredCharacter)?;
        self.letter(byte).map(|letter| i64::from(letter.width)).ok_or(Gdi32Case::UnmeasuredCharacter)
    }

    /// GetCharWidth32W の答える、UTF-16 の単位 `unit` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無いか、1252 の SYSTEM_FONT の他の 0x20 から 0x7E の外の単位なら `None`
    /// - 後: 255 までは同じ番号のバイトの字、先は既定の字の表の幅 @test(sake::guests westfont::the_default_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows)
    #[must_use]
    pub fn unit_width(&self, unit: u16) -> Option<u16> {
        let [_, _, default, ..] = self.tail;
        let known = self.is_western_system() || matches!(unit, 0x20..=0x7E);
        let byte = match unit.to_le_bytes() {
            [byte, 0] => byte,
            _ => default,
        };
        self.letter(byte).filter(|_| known).map(|letter| letter.width)
    }

    /// 文字集合の番号 `code` (0xFF を超えれば 2 バイトの字) の、GetCharWidth32A の答える送り幅。
    ///
    /// # 契約
    /// - 拒む: 既定の字がフォントに無ければ `None`
    /// - 後: 表の字の幅。日本語のフォントの表に無い 0 と 0x0D は 0、2 バイトの字は [`LINKED`] @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    #[must_use]
    pub fn code_step(&self, code: u32) -> Option<u16> {
        let [first, ..] = self.tail;
        match u8::try_from(code) {
            Ok(byte @ (0 | 0x0D)) if self.doubles() && byte < first => Some(0),
            Ok(byte) => self.letter(byte).map(|letter| letter.width),
            Err(_) => Some(LINKED),
        }
    }

    /// 文字列 `text` の字。日本語の文字集合のフォントなら 932 の先のバイトと続くバイトの対を一つの字にする。
    ///
    /// # 契約
    /// - 拒む: [`single`](Self::single) の拒む字なら、その場合
    /// - 後: 字ごとの (字、バイト数) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    pub fn cells(&self, text: &[u8]) -> Result<Vec<(Cell<'_>, usize)>, Gdi32Case> {
        if !self.doubles() {
            return text.iter().map(|byte| Ok((self.single(*byte)?, 1))).collect();
        }
        let cell = |unit: Unit| match unit.trail() {
            Some(trail) => {
                let units = drawn_japanese(&[unit.first(), trail]).absent_default(Absent::NotFound);
                let [code] = units[..] else { return Err(Gdi32Case::UnmeasuredCharacter) };
                Ok((Cell::Linked(code), 2))
            }
            None if is_lead(unit.first()) => Ok((Cell::Linked(KATAKANA_MIDDLE_DOT), 1)),
            None => Ok((self.single(unit.first())?, 1)),
        };
        let mut units = units(text);
        core::iter::from_fn(|| units.read()).map(cell).collect()
    }
}

impl Cell<'_> {
    /// 送り幅。
    ///
    /// # 契約
    /// - 後: 自分の字は表の幅、つないだフォントの字は [`LINKED`]、0x80 は [`ELSEWHERE`]、他は 0 @test(sake::guests japan::gditext::the_japanese_host_matches_windows) @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows)
    #[must_use]
    pub fn step(self) -> i64 {
        match self {
            Cell::Own(letter) => i64::from(letter.width),
            Cell::Linked(_) => i64::from(LINKED),
            Cell::Elsewhere => i64::from(ELSEWHERE),
            Cell::Nothing => 0,
        }
    }
}
