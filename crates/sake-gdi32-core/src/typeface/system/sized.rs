//! 大きさを決めた面と、字の送り幅。

use super::*;

/// 同じグリフの、二通りの送り幅。
#[derive(Clone, Copy, Debug)]
pub struct Stepping {
    /// 輪郭の命令の送り幅 (画素)。
    pub outline: i32,
    /// hmtx から決めた送り幅 (画素)。
    pub spaced: i32,
}

/// 面と大きさと太字。
#[derive(Debug)]
pub struct Sized<'a> {
    /// ファイル。
    pub file: &'a FontFile,
    /// 面。
    pub face: &'a Face,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// em の画素の数。
    pub size: Ppem,
    /// 太字を合成するか。
    pub bold: bool,
    /// 行と英字の寸法がこの面のものでない書体の、その寸法。
    pub shell: Option<&'static ShellFont>,
}

/// 論理フォント `logical` の面と大きさ。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、斜体の面の無い斜体 (`Styled`)、[`styles::suits`] の拒む面か、傾きか、[`across`] の拒む幅か、幅を頼んだ MS Shell Dlg 2 か、[`ShellFont::of`] の拒む高さ (`Unmeasured`)、[`ppem`] と [`FontFile::cell_ppem`] の両方が拒む高さ (`Unsized`)
/// - 後: 面と、em の画素の数と、太字を合成するか @test(sake::guests sysfont::the_default_host_matches_windows)
pub fn sized<'a>(files: &'a [FontFile], at: SystemFace, logical: &Font) -> Result<Sized<'a>, SystemError> {
    let file = files.get(at.file).ok_or(SystemError::NoFace)?;
    let face = file.faces.get(at.face).ok_or(SystemError::NoFace)?;
    if logical.is_italic() && !styles::italic(face) {
        return Err(SystemError::Styled);
    }
    if !styles::suits(face, styles::Style { weight: logical.weight(), italic: logical.is_italic() }) {
        return Err(SystemError::Unmeasured);
    }
    let bold = styles::emboldens(face.weight, logical.weight());
    if logical.is_turned() {
        return Err(SystemError::Unmeasured);
    }
    let height = logical.effective_height();
    let (tall, shell) = match at.choice {
        // 幅を頼んだものは測っていない。
        Choice::Shell if logical.width() != 0 => return Err(SystemError::Unmeasured),
        Choice::Shell => {
            let shell = ShellFont::of(height, bold)?;
            (shell.linked, Some(shell))
        }
        Choice::Named | Choice::Mapped => (ppem(height, face.line_is_em()).or_else(|| file.cell_ppem(face, height)).ok_or(SystemError::Unsized)?, None),
        Choice::Substituted => {
            let asked = ppem(height, face.line_is_em()).ok_or(SystemError::Unsized)?;
            (if at.code_page == CodePage::Western && logical.width() == 0 { western_dialog_ppem(asked) } else { asked }, None)
        }
    };
    let wide = across(logical.width(), tall, face.average_width, face.upm).ok_or(SystemError::Unmeasured)?;
    Ok(Sized { file, face, code_page: at.code_page, size: Ppem { wide, tall }, bold, shell })
}

/// 欧米の版の MS Shell Dlg (別名は一つ、[`SUBSTITUTES_WESTERN`]) の、頼んだ em の画素の数 `asked` の字の em の画素の数。
///
/// Windows (guest/shellsnap.golden): 9 から 12 は 11、13 から 15 は 13 の字の寸法と画素で、"Microsoft Sans Serif" を直接頼むと頼んだ大きさのまま。
///
/// # 契約
/// - 後: 9 から 12 は 11、13 から 15 は 13、他はそのまま @test(sake::guests shellsnap::the_default_host_matches_windows)
const fn western_dialog_ppem(asked: u32) -> u32 {
    match asked {
        9..=12 => 11,
        13..=15 => 13,
        other => other,
    }
}

impl Sized<'_> {
    /// 文字 `code` (Unicode の符号位置) のグリフの番号と送り幅。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`、[`Sized::units`]・[`Sized::widened`]・[`Sized::designed`] の拒むもの、LTSH の無い可変の幅の面は `Unmeasured`
    /// - 後: cmap のグリフの番号と、その送り幅。MS Shell Dlg 2 の英字は [`ShellFont::letter`]。可変の幅の面の、比例し始める大きさ ([`hinted`]) より下は [`Sized::designed`]、他は [`doubles`] による [`Sized::widened`] @test(the_pgothic_advances_follow_hmtx) @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests glyphadvance::the_default_host_matches_windows) @test(sake::guests japan::glyphdense::the_japanese_host_matches_windows)
    pub fn placed(&self, code: u32) -> Result<(u16, i32), SystemError> {
        let glyph = self.glyph(code)?;
        if let Some(width) = self.shell.and_then(|shell| shell.letter(code)) {
            return Ok((glyph, width));
        }
        Ok((glyph, self.stepped(glyph, doubles(code, double_byte(code), self.code_page))?))
    }

    /// 行の高さ (tmHeight)。
    ///
    /// # 契約
    /// - 拒む: [`Sized::rows`] の拒むもの、32 ビットに収まらなければ `Unsized`
    /// - 後: 行の上と下の画素の数の和 @test(the_pgothic_dialog_font_has_measured_base_units)
    pub fn height(&self) -> Result<i32, SystemError> {
        self.rows()?.height().ok_or(SystemError::Unsized)
    }

    /// グリフ `glyph` の送り幅。`doubled` は、等幅の面の全角を半角の画素の数の 2 倍にするか ([`doubles`])。文字の分からないグリフなら `None`。
    ///
    /// # 契約
    /// - 拒む: [`Sized::units`]・[`Sized::widened`]・[`Sized::designed`] の拒むもの、
    /// - 後: em の単位で幅の無いグリフは (太字でも) 0、可変の幅の面の、比例し始める大きさ ([`hinted`]) より下は [`Sized::designed`]、他は [`Sized::widened`] @test(sake::guests textwide::the_default_host_matches_windows) @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows)
    pub fn stepped(&self, glyph: u16, doubled: Option<bool>) -> Result<i32, SystemError> {
        if self.units(glyph)? == 0 {
            return Ok(0);
        }
        if self.instructed(glyph) {
            return self.designed(glyph);
        }
        self.widened(u32::from(self.units(glyph)?), doubled)
    }

    /// グリフ `glyph` の送り幅が、この大きさでは hmtx に比例しないか。
    ///
    /// # 契約
    /// - 後: 可変の幅の面で、比例し始める大きさ ([`hinted`]) より下なら真。LTSH の無い面 (Verdana) はどの大きさでも字の命令が決めるので真 @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows) @test(sake::guests verdana::the_default_host_matches_windows)
    fn instructed(&self, glyph: u16) -> bool {
        !self.face.fixed_pitch && self.file.linear_from(self.face, glyph).is_none_or(|linear| hinted(self.size.wide, linear))
    }

    /// 輪郭から描いたグリフ `glyph` の進み (GLYPHMETRICS の gmCellIncX)。`advance` は文字列に描くときの送り幅 ([`Sized::placed`])。
    ///
    /// Windows 実機 (808、guest/glyphchar.ja-golden の 18 画素の MS PGothic の U+FF7A): 埋め込みビットマップの像の送り幅は 10 でも、進みは輪郭の命令の送り幅の 9。
    ///
    /// # 契約
    /// - 拒む: LTSH の無い可変の幅の面は `Unmeasured`、太字の幅が溢れれば `Undrawable`
    /// - 後: hmtx に比例しない大きさでは、命令の送り幅 `outline` (太字は 1 画素広い)、他は `spaced` @test(sake::guests japan::glyphchar::the_japanese_host_matches_windows)
    pub fn outlined(&self, glyph: u16, Stepping { outline, spaced }: Stepping) -> Result<i32, SystemError> {
        if self.instructed(glyph) { emboldened(outline, self.bold).ok_or(SystemError::Undrawable) } else { Ok(spaced) }
    }

    /// 面に無い文字の代わりに描くグリフの番号と送り幅: 既定の文字 (U+FF65) の、面のファイルのグリフ。
    ///
    /// # 契約
    /// - 拒む: [`Sized::placed`] の拒むもの
    /// - 後: 半角の中点のグリフと、その送り幅 @test(sake::guests japan::glyphchar::the_japanese_host_matches_windows)
    pub fn undefined(&self) -> Result<(u16, i32), SystemError> {
        self.placed(LINKED_MIDDLE_DOT)
    }

    /// 大きさに比例しないグリフ `glyph` の送り幅: 埋め込みビットマップの像の送り幅、像が無ければ字の命令 (TrueType の hinting) の決める送り幅。
    ///
    /// Windows 実機 (guest/kanawidth.ja-golden の MS PGothic): 10 から 22 画素は像の送り幅、像の無い 23 画素からは命令の送り幅。
    /// 太字の合成は像のある大きさでも 1 画素広い (guest/glyphforms.golden の 24 画素の太さ 700、guest/widedbcs.golden、guest/wiztext.ja-golden の 12 と 16 画素の像)。
    ///
    /// # 契約
    /// - 拒む: 読めないビットマップは `Strike`、命令を実行できなければ `Undrawable`
    /// - 後: 像か命令の送り幅に、[`Sized::emboldened`] の太字の分を足したもの @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests widedbcs::the_default_host_matches_windows) @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
    fn designed(&self, glyph: u16) -> Result<i32, SystemError> {
        let strikes = self.face.bitmaps.and_then(|index| self.file.strikes.get(index)).zip(self.size.square());
        let advance = match strikes.map(|(strikes, ppem)| strikes.dots(ppem, glyph)).absent(Absent::NotFound, Err(StrikeError::NoStrike)) {
            Ok(dots) => i32::from(dots.advance),
            // 描ける命令の外を使う面 (Segoe UI・Verdana) は、命令の決めた幅を hdmx か全ての命令の実行 ([`FontFile::instructed_advance`]) で引く。
            Err(StrikeError::NoStrike | StrikeError::NoGlyph) => match self.file.hinted(self.face, glyph, self.size) {
                Some(hinted) => hinted.advance,
                None => i32::from(self.file.instructed_advance(self.face, glyph, self.size).ok_or(SystemError::Undrawable)?),
            },
            Err(error @ StrikeError::Unreadable) => return Err(SystemError::Strike(error)),
        };
        emboldened(advance, self.bold).ok_or(SystemError::Unsized)
    }

    /// 文字 `code` (Unicode の符号位置) のグリフの番号。
    ///
    /// # 契約
    /// - 拒む: 面の対応 (cmap) に無ければ `MissingGlyph`
    /// - 後: cmap のグリフの番号 @test(the_pgothic_advances_follow_hmtx)
    pub fn glyph(&self, code: u32) -> Result<u16, SystemError> {
        self.face.glyph_of(code).ok_or(SystemError::MissingGlyph)
    }

    /// em の単位の幅 `units` の画素の数。等幅の面の、平均の幅の 2 倍の幅 (全角) は、`doubled` なら平均の幅の画素の数の 2 倍。太字の合成は [`Sized::emboldened`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`、`doubled` で幅が変わるのに `doubled` が無ければ `Unmeasured`
    /// - 後: 等幅の面の全角で `doubled` が真なら平均の幅の [`scaled`] の 2 倍、他は [`scaled`] の値に、[`Sized::emboldened`] の太字の分を足したもの @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows)
    pub(super) fn widened(&self, units: u32, doubled: Option<bool>) -> Result<i32, SystemError> {
        let glyph = Glyph { units, average: i32::from(self.face.average_width), fixed: self.face.fixed_pitch };
        let Widths { plain, twice } = Em { ppem: self.size.wide, upm: self.face.upm }.widened(glyph).ok_or(SystemError::Unsized)?;
        let width = if twice == plain || !doubled.ok_or(SystemError::Unmeasured)? { plain } else { twice };
        emboldened(width, self.bold).ok_or(SystemError::Unsized)
    }

    /// 行の基線から上と下の画素の数 (tmAscent と tmDescent)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `Unsized`
    /// - 後: MS Shell Dlg 2 は [`ShellFont`] の値、VDMX にその大きさのある面はその値 ([`FontFile::device_rows`])、他は usWinAscent と usWinDescent の [`scaled`] @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests msgbox::the_default_host_matches_windows)
    pub(super) fn rows(&self) -> Result<Rows, SystemError> {
        if let Some(shell) = self.shell {
            return Ok(Rows { ascent: shell.ascent, descent: shell.descent });
        }
        if let Some((above, below)) = self.file.device_rows(self.face, self.size.tall) {
            return Ok(Rows { ascent: i32::from(above), descent: i32::from(below) });
        }
        let line = WinLine { ascent: u32::from(self.face.win_ascent), line: self.face.win_line };
        line.rows(Em { ppem: self.size.tall, upm: self.face.upm }).ok_or(SystemError::Unsized)
    }

    /// グリフ `glyph` の送り幅 (em の単位)。
    ///
    /// # 契約
    /// - 拒む: hmtx が空なら `NoFace`
    /// - 後: hmtx の送り幅 (後ろのグリフは最後の値) @test(the_pgothic_advances_follow_hmtx)
    fn units(&self, glyph: u16) -> Result<u16, SystemError> {
        self.face.advances.get(usize::from(glyph)).or(self.face.advances.last()).copied().ok_or(SystemError::NoFace)
    }
}

/// 文字 `code` が CP932 で 2 バイトの字か。CP932 に無い字は `None`。
///
/// # 契約
/// - 拒む: CP932 に無い字なら `None`
/// - 後: [`encode`] の似た字に置き換えない答えが 2 バイトか @test(the_full_width_letters_depend_on_the_code_page)
pub(super) fn double_byte(code: u32) -> Option<bool> {
    match encode(u16::try_from(code).ok()?, false) {
        Encoded::Two(..) => Some(true),
        Encoded::One(_) => Some(false),
        Encoded::Default => None,
    }
}

/// 等幅の面の全角の字 `code` の送り幅を、半角の画素の数の 2 倍にするか。`double_byte` は CP932 で 2 バイトの字か ([`double_byte`])。
///
/// 偽なら em の単位の幅をそのまま画素にする。二つは半角の幅に端数の出る大きさでだけ違う。Windows 実機で CP932 の全ての字を測った:
/// 既定の ANSI コードページが 932 なら 2 バイトの字の全て (808、guest/glyphdense.ja-golden)、1252 ならギリシャ文字・キリル文字・ローマ数字・
/// 数学の記号・罫線と全角の空白の他 (CI の Windows、guest/glyphadvance.golden)。
///
/// # 契約
/// - 拒む: CP932 に無い字 (測っていない) なら `None`
/// - 後: 932 なら `double_byte`、1252 なら上の測った範囲の外 @kani(gdi_system_doubles) @test(the_full_width_letters_depend_on_the_code_page)
pub(super) const fn doubles(code: u32, double_byte: Option<bool>, code_page: CodePage) -> Option<bool> {
    match (double_byte, code_page) {
        (None, _) => None,
        (Some(double_byte), CodePage::Japanese) => Some(double_byte),
        (Some(_), CodePage::Western) => Some(!matches!(code, 0..=0x0451 | 0x2160..=0x2312 | 0x2500..=0x254B | 0x3000)),
    }
}
