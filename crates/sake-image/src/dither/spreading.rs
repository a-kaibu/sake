//! 誤差を隣の画素へ配る。

use super::*;

/// 誤差を散らすときの、色の選び方。
#[derive(Clone, Debug, Save)]
pub(super) struct Spreading {
    /// 最も近い色の表。
    #[save(1)]
    pub(super) nearest: Nearest,
    /// 番目から色への表。
    #[save(2)]
    pub(super) colors: Vec<Pixel>,
    /// 灰色へ変えるなら、その曲線。
    #[save(3)]
    pub(super) gray: Option<Box<Curve>>,
}

impl Spreading {
    /// 一行の画素の番目を決め、誤差を次の行へ渡す。`backward` なら右から。
    ///
    /// 誤差の並びは一つだけで、読んだ所へ次の行の分を書く。行の右の外の四つは、行の始めに 0 にする。
    ///
    /// # 契約
    /// - 後: 画素ごとの番目 @test(errors_spread_as_measured) @test(sake::guests wicspread::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Vec<[i32; _]>, &[[u8; _]], bool) -> Vec<u8>)]
    pub(super) fn row(&self, cells: &mut Vec<[i32; 3]>, pixels: &[Pixel], backward: bool) -> Vec<u8> {
        let edge = pixels.len().saturating_add(1);
        if cells.len() < edge.saturating_add(4) {
            cells.resize(edge.saturating_add(4), [0; 3]);
        }
        for cell in cells.iter_mut().skip(edge).take(4) {
            *cell = [0; 3];
        }
        let mut chosen = vec![0; pixels.len()];
        let (mut carried, mut corner) = ([0; 3], [0; 3]);
        for step in 0..pixels.len() {
            let at = if backward { pixels.len().saturating_sub(step).saturating_sub(1) } else { step };
            let slot = at.saturating_add(1);
            let (Some(&pixel), Some(value), Some(cell)) = (pixels.get(at), chosen.get_mut(at), cells.get_mut(slot)) else { continue };
            let [blue, green, red, _] = pixel;
            let errors = sum(*cell, carried);
            let shown = match &self.gray {
                Some(curve) => [curve.gray(red, green, blue); 3],
                None => [blue, green, red],
            };
            let [blue, green, red] = [corrected(shown[0], errors[0]), corrected(shown[1], errors[1]), corrected(shown[2], errors[2])];
            *value = self.nearest.index([blue, green, red, u8::MAX]);
            let [b, g, r, _] = self.colors.get(usize::from(*value)).copied().absent(Absent::PastEnd, BLACK);
            let [ahead, behind, under, far] = shares([apart(blue, b), apart(green, g), apart(red, r)]);
            *cell = sum(under, corner);
            let passed = if backward { slot.saturating_add(1) } else { at };
            if let Some(cell) = cells.get_mut(passed) {
                *cell = sum(*cell, behind);
            }
            (carried, corner) = (ahead, far);
        }
        // 最後の画素の先の一つにも 1/16 を置く。右の外なら、次に広い行を続けたときに現れる。
        let past = if backward { 0 } else { edge };
        if let Some(cell) = cells.get_mut(past) {
            *cell = corner;
        }
        chosen
    }
}

/// 誤差の 7/16・3/16・5/16・1/16 の、16 倍の値。
///
/// # 契約
/// - 前: 誤差は -255 から 255
/// - 後: 和は誤差の 16 倍 @kani(errors_are_handed_on_whole)
pub(super) fn shares(error: [i32; 3]) -> [[i32; 3]; 4] {
    [error.map(|e| e.wrapping_mul(7)), error.map(|e| e.wrapping_mul(3)), error.map(|e| e.wrapping_mul(5)), error]
}

/// 三つの成分ごとの和。
///
/// # 契約
/// - 後: 成分ごとの和 @kani(errors_are_handed_on_whole)
pub(super) const fn sum([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> [i32; 3] {
    [a.wrapping_add(d), b.wrapping_add(e), c.wrapping_add(f)]
}

/// 誤差を足した成分。
///
/// # 契約
/// - 後: 16 倍の誤差を 16 で割って切り捨てて足し、0〜255 に切り詰めた値 @kani(corrected_values_stay_bytes)
pub(super) fn corrected(value: u8, error: i32) -> u8 {
    let [byte, ..] = i32::from(value).wrapping_add(error >> 4).clamp(0, 255).to_le_bytes();
    byte
}

/// 二つの成分の差。
///
/// # 契約
/// - 後: -255 から 255 の差 @kani(corrected_values_stay_bytes)
pub(super) fn apart(shown: u8, chosen: u8) -> i32 {
    i32::from(shown).wrapping_sub(i32::from(chosen))
}
