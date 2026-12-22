//! 機械のフォントの、グリフの命令を実行した輪郭。
//!
//! GetGlyphOutlineW の形は、TrueType の命令 (fpgm・prep・グリフの命令) を白黒の描画の向きで実行した輪郭から作る
//! (guest/glyphhash.golden の CP932 の全ての字)。命令は純粋な Rust の skrifa が実行する。skrifa は途中の点も f32 の画素で渡すので、
//! 1/128 画素の整数に戻す (26.6 の点と、続く制御点の真ん中の点は、どれも 1/128 画素の倍数)。

use super::cleartype::Point;
use skrifa::outline::{AdjustedMetrics, DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, Target};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// 1 画素の単位の数。
pub(super) const UNITS: i64 = 128;

/// 画素の値 `pixels` を 1/128 画素の整数にする。
///
/// # 契約
/// - 拒む: 1/128 画素の倍数でないか、大きさが 2^17 画素以上か、数でなければ `None`
/// - 後: 128 × `pixels` @kani(gdi_hinted_units)
///
/// 篩型で絞らない: 値はどの値でも (ビットを分けるだけ)
#[flux_rs::spec(fn(f32) -> Option<i64>)]
fn units(pixels: f32) -> Option<i64> {
    /// 仮数の下位の 23 ビット。
    const FRACTION: u32 = 0x007F_FFFF;
    let bits = pixels.to_bits();
    if bits.trailing_zeros() >= 31 {
        return Some(0);
    }
    // 値 = 仮数 (24 ビット) × 2^(指数 - 150)、128 倍は 2^(指数 - 143)。
    let exponent = (bits >> 23) & 0xFF;
    let below = 143u32.checked_sub(exponent).filter(|below| *below <= 23)?;
    let mantissa = (bits & FRACTION) | FRACTION.wrapping_add(1);
    let size = i64::from(mantissa >> below);
    if size << below != i64::from(mantissa) {
        return None;
    }
    Some(if bits >> 31 == 0 { size } else { size.wrapping_neg() })
}

/// skrifa の線を輪郭の点の列に集める。
#[derive(Default)]
struct Pen {
    /// 閉じた輪郭と、途中の輪郭 (最後)。
    contours: Vec<Vec<Point>>,
    /// 1/128 画素の整数にできない点か、三次曲線があった。
    broken: bool,
}

impl Pen {
    /// 途中の輪郭に点を足す。
    ///
    /// # 契約
    /// - 後: 1/128 画素の整数にできれば点を足し、できなければ `broken` を立てた @test(the_hinted_outline_is_that_of_freetype)
    /// - 変える: self
    fn point(&mut self, x: f32, y: f32, on: bool) {
        match (units(x), units(y), self.contours.last_mut()) {
            (Some(x), Some(y), Some(contour)) => contour.push(Point { x, y, on }),
            _ => self.broken = true,
        }
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push(Vec::new());
        self.point(x, y, true);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.point(x, y, true);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.point(cx, cy, false);
        self.point(x, y, true);
    }

    fn curve_to(&mut self, _cx0: f32, _cy0: f32, _cx1: f32, _cy1: f32, _x: f32, _y: f32) {
        self.broken = true;
    }

    fn close(&mut self) {}
}

/// 面 `face` (ファイル `bytes` の面の番号) のグリフ `glyph` の、em が `ppem` 画素の大きさの輪郭 (1/128 画素、y は上向き)。
///
/// # 契約
/// - 拒む: 面かグリフを読めないか、命令が失敗するか、1/128 画素の整数でない点か三次曲線があれば `None`
/// - 後: 命令を白黒の描画の向きで実行した輪郭。続く制御点の真ん中の点も曲線の上の点として入る。輪郭の無いグリフは空 @test(the_hinted_outline_is_that_of_freetype)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[u8], u32, u16, u16) -> Option<Vec<Vec<Point>>>)]
pub(super) fn outline(bytes: &[u8], face: u32, glyph: u16, ppem: u16) -> Option<Vec<Vec<Point>>> {
    let (pen, _) = drawn(bytes, face, glyph, ppem)?;
    (!pen.broken).then_some(pen.contours)
}

/// 面 `face` (ファイル `bytes` の面の番号) のグリフ `glyph` の命令が決める、em が `ppem` 画素の大きさの送り幅の画素の数。
///
/// # 契約
/// - 拒む: 面かグリフを読めないか、命令が失敗するか、送り幅が画素の整数でなければ `None`
/// - 後: 命令を実行した後の送り幅 @test(sake::guests kanawidth_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[u8], u32, u16, u16) -> Option<i32>)]
pub(super) fn advance(bytes: &[u8], face: u32, glyph: u16, ppem: u16) -> Option<i32> {
    let (_, metrics) = drawn(bytes, face, glyph, ppem)?;
    let width = units(metrics.advance_width?)?;
    if width.checked_rem(UNITS)? != 0 {
        return None;
    }
    i32::try_from(width.checked_div(UNITS)?).ok()
}

/// 面 `face` のグリフ `glyph` の命令を、em が `ppem` 画素の大きさの白黒の描画の向きで実行して集めた輪郭と寸法。
///
/// # 契約
/// - 拒む: 面かグリフを読めないか、命令が失敗すれば `None`
/// - 後: 輪郭のペンと、命令を実行した後の寸法 @test(the_hinted_outline_is_that_of_freetype)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[u8], u32, u16, u16) -> Option<(Pen, AdjustedMetrics)>)]
fn drawn(bytes: &[u8], face: u32, glyph: u16, ppem: u16) -> Option<(Pen, AdjustedMetrics)> {
    let font = FontRef::from_index(bytes, face).ok()?;
    let glyphs = font.outline_glyphs();
    let options = HintingOptions { engine: Engine::Interpreter, target: Target::Mono };
    let instance = HintingInstance::new(&glyphs, Size::new(f32::from(ppem)), LocationRef::default(), options).ok()?;
    let mut pen = Pen::default();
    let metrics = glyphs.get(GlyphId::new(u32::from(glyph)))?.draw(DrawSettings::hinted(&instance, false), &mut pen).ok()?;
    Some((pen, metrics))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
