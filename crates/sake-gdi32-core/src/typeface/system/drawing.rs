//! 送り幅と行の画素。

use super::*;

/// 文字 `code` (Unicode の符号位置) の送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] と [`Sized::placed`] の拒むもの
/// - 後: hmtx の送り幅を [`scaled`] で大きさにした値 (Windows 実機 guest/sysfont.golden の widths・letters、guest/strikes.golden)。太字の合成は 1 広い @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
pub fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<i32, SystemError> {
    sized(files, face, logical)?.placed(code).map(|(_, width)| width)
}

/// 可変の幅の面のグリフの送り幅が、em が `ppem` 画素の大きさで hmtx の値に比例しないか。`linear` は比例し始める大きさ (LTSH の yPels)。
///
/// Windows 実機 (guest/kanawidth.ja-golden、msgothic.ttc の可変の幅の面の 8 から 32 画素): LTSH の yPels から上で大きさに比例し、
/// 下では像か字の命令が決める ([`Sized::designed`])。
///
/// # 契約
/// - 後: `ppem` が `linear` より小さければ真 @kani(gdi_system_hinted) @test(sake::guests japan::kanawidth::the_japanese_host_matches_windows)
#[must_use]
pub fn hinted(ppem: u32, linear: u8) -> bool {
    ppem < u32::from(linear)
}

/// 描く大きさの上限 (em の画素の数): 太字の合成と、そうでない面のまま。
const LARGEST_BOLD: u32 = 100;

const LARGEST: u32 = 200;

/// 品質 `quality` のフォントを、埋め込みのビットマップのある大きさでビットマップの点で描くか。`gray` はその大きさで面の gasp が灰色の
/// なめらかさを許すか ([`Face::grays`])。
///
/// # 契約
/// - 後: ANTIALIASED (4) は gasp が灰色を許さない大きさだけ、他の 0 から 6 は必ず描く。7 からは測っていないので偽 @test(sake::guests textstrike::the_default_host_matches_windows) @test(the_antialiased_quality_follows_the_gasp_table)
#[must_use]
pub const fn draws_strike(quality: u8, gray: Option<bool>) -> bool {
    match quality {
        0..=3 | 5 | 6 => true,
        4 => matches!(gray, Some(false)),
        7..=u8::MAX => false,
    }
}

/// 文字の列 `letters` を描く並び: tmAscent・行の高さと、文字ごとの送り幅と画素。
///
/// Windows (guest/textstrike.golden): 面に埋め込みのビットマップがある大きさは、ビットマップの点をそのまま白黒で描き、送り幅は
/// ビットマップの寸法でなく hmtx の [`scaled`]。`paletted` は描く先が 8 ビットの画素かで、他の大きさはそこへ [`bilevel::line`] で描く。
///
/// # 契約
/// - 拒む: [`sized`]・[`metrics`] の拒むもの、文字があれば、[`Sized::lettered`]・[`bilevel::line`] の拒むもの、埋め込みのビットマップの大きさで [`draws_strike`] の描かない品質なら `Unmeasured`、ビットマップを引けない文字は `Strike`、他の大きさで ClearType でない品質か、命令を使う大きさか、横と縦の違う大きさか、測った上限を超える大きさなら `Unmeasured`、輪郭を描けなければ `Undrawable`
/// - 後: 文字の順の送り幅と、埋め込みのビットマップ (太字は [`Dots::struck_twice`]) か [`cleartype::image`] の像か [`bilevel::line`] の画素 (文字が無ければどの品質でも画素も無い @test(sake::guests textkeep::the_default_host_matches_windows))。基線から上 tmAscent・下 tmDescent の行だけを描く @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
pub fn line(files: &[FontFile], face: SystemFace, logical: &Font, letters: &[Letter], paletted: bool) -> Result<Line, SystemError> {
    let found = sized(files, face, logical)?;
    let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
    let metrics = metrics(files, face, logical)?;
    if letters.is_empty() {
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, steps: Vec::new(), letters: Letters::Images(Vec::new()) });
    }
    if styles::unpainted(found.face) {
        return Err(SystemError::Unmeasured);
    }
    if paletted && !found.face.has_strike(ppem) {
        return bilevel::line(files, face, logical, letters);
    }
    if found.face.has_strike(ppem) {
        if !draws_strike(logical.quality(), found.face.grays(ppem)) {
            return Err(SystemError::Unmeasured);
        }
        let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).ok_or(SystemError::Strike(StrikeError::NoStrike))?;
        let (mut steps, mut dots) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
        for &letter in letters {
            let (glyph, step) = found.lettered(letter)?;
            let plain = strikes.dots(ppem, glyph).map_err(SystemError::Strike)?;
            steps.push(step);
            dots.push(if found.bold { plain.struck_twice().ok_or(SystemError::Unsized)? } else { plain });
        }
        return Ok(Line { ascent: metrics.ascent, height: metrics.height, steps, letters: Letters::Dots(dots) });
    }
    let largest = if found.bold { LARGEST_BOLD } else { LARGEST };
    if !CLEARTYPE_QUALITIES.contains(&logical.quality()) || ppem > largest {
        return Err(SystemError::Unmeasured);
    }
    let (mut steps, mut images) = (Vec::with_capacity(letters.len()), Vec::with_capacity(letters.len()));
    for &letter in letters {
        let (glyph, step) = found.lettered(letter)?;
        let plain = found.face.draws_plain_outlines(ppem);
        let drawn = fitted::Drawn { face: found.face, ppem, quality: logical.quality(), bold: found.bold, glyph };
        let image = if !plain && fitted::is_measured(&drawn) {
            fitted::image(found.file, found.size, &drawn).ok_or(SystemError::Undrawable)?
        } else {
            // 命令を使う大きさの、測っていない字は Windows の画素を作れないので断る。例外は MessageBox の書体の、命令を実行できない字だけ ([`Glyphs::MessageBox`])。
            if !plain && (logical.glyphs != Glyphs::MessageBox || found.file.hinted(found.face, glyph, found.size).is_some()) {
                return Err(SystemError::Unmeasured);
            }
            let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
            let dropout = |size| found.face.dropout(size).or((!plain).then_some(Dropout::Off));
            cleartype::image(&contours, found.face.upm, dropout, ppem, found.bold).ok_or(SystemError::Undrawable)?
        };
        steps.push(step);
        images.push(image);
    }
    Ok(Line { ascent: metrics.ascent, height: metrics.height, steps, letters: Letters::Images(images) })
}

/// 描く文字の並び ([`line`] の濃さの像か、[`bilevel::line`] の画素)。
pub struct Line {
    /// tmAscent。
    pub ascent: i32,
    /// tmHeight。
    pub height: i32,
    /// 文字ごとの送り幅。
    pub steps: Vec<i32>,
    /// 文字ごとの画素。
    pub letters: Letters,
}

/// 並べる文字ごとの画素。
pub enum Letters {
    /// 埋め込みのビットマップの点 (白黒)。
    Dots(Vec<Dots>),
    /// ClearType の濃さの像。
    Images(Vec<Image>),
    /// 平滑化しない輪郭の灯す画素の (列, 行)。行は基線のすぐ下が 0 ([`bilevel::line`])。
    Lit(Vec<Vec<(i64, i64)>>),
}

/// tmHeight (ダイアログの基準の単位の高さ)。
///
/// # 契約
/// - 拒む: [`sized`]・[`Sized::rows`] の拒むもの、32 ビットに収まらなければ `Unsized`
/// - 後: 行の上と下の画素の数の和 @test(the_pgothic_dialog_font_has_measured_base_units)
pub fn height(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<i32, SystemError> {
    sized(files, face, logical)?.height()
}
