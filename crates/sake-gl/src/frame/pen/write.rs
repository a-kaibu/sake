//! 画素の検査と、面への書き込み。

use super::*;

impl Pen<'_> {
    /// アルファの検査を通るか。
    ///
    /// # 契約
    /// - 後: 検査が切れているか、8 ビットに四捨五入したアルファが、切り捨てた基準との比べ方を通れば真 @test(fragments_pass_every_test)
    pub(super) fn alpha_passes(&self, fragment: &Fragment) -> bool {
        if !self.groups.enables.has(Cap::AlphaTest) {
            return true;
        }
        let (compare, reference) = self.groups.color.alpha;
        let [_, _, _, alpha] = fragment.color;
        let [_, _, _, scale] = self.scales;
        let alpha = if fragment.rounding == Rounding::Scaled { byte(alpha * (255.0 / scale)) } else { rounded(alpha) };
        passes(compare, u64::from(alpha), u64::from(byte(reference * 255.0)))
    }

    /// ステンシルと奥行きの検査を通るか。二つの面を書き換える。
    ///
    /// # 契約
    /// - 後: 両方を通れば真。ステンシルは落ちた所の演算、奥行きは通って書いてよいときだけ変わる @test(fragments_pass_every_test)
    #[flux_rs::spec(fn(&mut Self, usize, Distance) -> bool)]
    pub(super) fn buffers_pass(&mut self, at: usize, distance: Distance) -> bool {
        let state = &self.groups.stencil;
        let tested = self.groups.enables.has(Cap::StencilTest) && self.frame.format.stencil_bits() > 0;
        let [failed, behind, passed] = state.operations;
        if tested && !passes(state.compare, u64::from(state.reference & state.mask), u64::from(self.frame.stencil_at(at) & state.mask)) {
            self.frame.step_stencil(at, failed, *state);
            return false;
        }
        if self.groups.enables.has(Cap::DepthTest) {
            let depth = self.frame.format.depth;
            let value = match (distance, depth) {
                (Distance::Fixed(value), Depth::Bits32) | (Distance::Stored(value), _) => value,
                (Distance::Fixed(value), Depth::Bits16 | Depth::Unorm16 | Depth::Unorm24) => fixed_depth(crate::frame::depth_value(value, Depth::Bits32), depth),
                (Distance::Window(value), _) => fixed_depth(value, depth),
            };
            if !passes(self.groups.depth.compare, value, self.frame.depth_at(at)) {
                if tested {
                    self.frame.step_stencil(at, behind, *state);
                }
                return false;
            }
            if self.groups.depth.write != 0 && let Some(held) = self.frame.depth.get_mut(at) {
                *held = value;
            }
        }
        if tested {
            self.frame.step_stencil(at, passed, *state);
        }
        true
    }

    /// 色の番号を書く。
    ///
    /// # 契約
    /// - 後: 番号は切り捨て、ビットの演算の後、書いてよいビットだけが変わる @test(indexes_are_written_through_the_mask)
    #[flux_rs::spec(fn(&mut Self, usize, &Fragment))]
    pub(super) fn write_index(&mut self, at: usize, fragment: &Fragment) {
        let [index, ..] = fragment.color;
        let index = if fragment.rounding == Rounding::Span && self.groups.enables.has(Cap::Dither) { index + dither(fragment.x, self.frame.down(fragment.y)) } else { index };
        let (value, whole) = (index_word(f64::from(index)), self.frame.format.index_mask());
        for plane in self.planes {
            let value = if self.groups.enables.has(Cap::IndexLogicOp) { logic(self.groups.color.logic, Words { source: value, held: self.frame.index_at(*plane, at) }) } else { value };
            self.frame.write_index_at(*plane, at, value, self.groups.color.index_mask & whole);
        }
    }

    /// 色を書く。
    ///
    /// # 契約
    /// - 後: 混ぜ方・ディザ・ビットの演算の後、書いてよい成分だけが変わる @test(colors_are_rounded_as_measured)
    #[flux_rs::spec(fn(&mut Self, usize, &Fragment, Keeps))]
    pub(super) fn write_color(&mut self, at: usize, fragment: &Fragment, keeps: Keeps) {
        let thick = matches!(fragment.rounding, Rounding::Scaled | Rounding::Weighted(_));
        let color = if thick { fragment.color } else { fragment.color.map(|channel| channel.clamp(0.0, 1.0)) };
        let [red_bits, green_bits, blue_bits] = self.channels.bits();
        let held_alpha = self.frame.alpha_at(at);
        let bits = [red_bits, green_bits, blue_bits, held_alpha.map(|_| 8).absent(Absent::NotFound, 0)];
        let state = &self.groups.color;
        let small = red_bits < 8;
        let threshold = (small && self.groups.enables.has(Cap::Dither)).then(|| dither(fragment.x, self.frame.down(fragment.y)));
        let written = state.mask.map(|mask| mask != 0);
        // ドライバーのある機械の 8 ビットの面は、どの図形の色も単精度の積の最も近い整数 (guest/gl2round.golden)。
        let exact = self.groups.exact && red_bits == 8;
        let rounding = if exact { Rounding::Program } else { fragment.rounding };
        let storing = Storing { rounding, threshold, color: self.frame.format.color, whole: written == [true; 4] };
        let blending = self.groups.enables.has(Cap::Blend);
        let drawn = (!blending).then(|| match (thick, exact) {
            (true, true) => nearest_thick(color, bits),
            (true, false) => stored_thick(color, bits, threshold),
            (false, _) => storing.stored(color, bits),
        });
        for plane in self.planes {
            let Some(held) = self.frame.pixels_mut(*plane).get_mut(at) else { continue };
            let [red, green, blue] = self.channels.unpack(*held);
            let old = [red, green, blue, held_alpha.absent(Absent::NotFound, 0)];
            let mut new = drawn.absent_with(Absent::Declined, || {
                if state.modern.is_extended() {
                    let source = if thick { [color, self.scales] } else { [color, [1.0; 4]] };
                    return blended_modern((&state.modern, state.blend), source, Cell { held: [red, green, blue], bits: [red_bits, green_bits, blue_bits] }, held_alpha, threshold);
                }
                match fragment.rounding {
                    Rounding::Scaled => return blended_thick(state.blend, Thick { source: color, held: old, scales: self.scales, bits }, if small { threshold.absent(Absent::Omitted, 0.5) } else { 0.0 }),
                    Rounding::Weighted(weight) => return weighted(state.blend, color, weight, Cell { held: [red, green, blue], bits: [red_bits, green_bits, blue_bits] }),
                    Rounding::Nearest | Rounding::Half | Rounding::Image | Rounding::Span | Rounding::Floor | Rounding::Program => {}
                }
                let pair = Pair { source: color, held: [red, green, blue], held_alpha };
                if small { blended_small(state.blend, pair, [red_bits, green_bits, blue_bits], threshold.absent(Absent::Omitted, 0.5)) } else { blended(state.blend, pair, fragment.figure) }
            });
            if self.groups.enables.has(Cap::ColorLogicOp) {
                new.iter_mut().zip(old).zip(bits).for_each(|((new, old), bits)| {
                    let [low, ..] = logic(state.logic, Words { source: u32::from(*new), held: u32::from(old) }).to_le_bytes();
                    *new = low & largest(bits);
                });
            }
            for ((new, old), written) in new.iter_mut().zip(old).zip(written) {
                if !written {
                    *new = old;
                }
            }
            let [red, green, blue, alpha] = new;
            let spare = if keeps == Keeps::Spare { *held & SPARE } else { 0 };
            *held = self.channels.pack([red, green, blue]) | spare;
            if let Some(held) = self.frame.alpha.get_mut(at).filter(|_| keeps != Keeps::Alpha) {
                *held = alpha;
            }
        }
    }
}

/// 混ぜない色を面の成分にする仕方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Storing {
    /// 画素の丸め方。
    pub(super) rounding: Rounding,
    /// ディザの値 (掛けなければ `None`)。
    pub(super) threshold: Option<f32>,
    /// 面の色のビット。
    pub(super) color: Color,
    /// 全ての成分を書くか。
    pub(super) whole: bool,
}

impl Storing {
    /// 0 から 1 の色 `color` の、ビット数 `bits` の成分。
    ///
    /// # 契約
    /// - 後: 成分ごとの最も大きい値を掛け、面と画素の丸め方で足す値を足して切り捨てた値。無い成分は 0 @test(colors_are_rounded_as_measured)
    pub(super) fn stored(&self, color: [f32; 4], bits: [u8; 4]) -> [u8; 4] {
        let [red, green, blue, alpha] = color;
        let [red_bits, green_bits, blue_bits, alpha_bits] = bits;
        let one = |value: f32, bits: u8| {
            let most = f32::from(largest(bits));
            let scaled = value * most;
            // プログラムの色は、単精度の積を最も近い整数へ丸める。真ん中の値は偶数の側。ディザは足して切り捨てる。
            byte(if matches!(self.rounding, Rounding::Program) && self.threshold.is_none() { scaled.round_ties_even() } else { scaled + self.added(bits) })
        };
        [one(red, red_bits), one(green, green_bits), one(blue, blue_bits), one(alpha, alpha_bits)]
    }

    /// ビット数 `bits` の成分を切り捨てる前に足す値。
    ///
    /// # 契約
    /// - 後: ディザの値、0、1/32、半分のどれか。8 ビットの成分に半分は足さない @test(colors_are_rounded_as_measured)
    pub(super) fn added(&self, bits: u8) -> f32 {
        if let Some(threshold) = self.threshold {
            return threshold;
        }
        let thirty_second = 1.0 / 32.0;
        match (self.rounding, bits) {
            (Rounding::Floor | Rounding::Scaled | Rounding::Weighted(_), _) | (Rounding::Image | Rounding::Nearest, 8) => 0.0,
            (Rounding::Span, 8) => thirty_second,
            // 全ての成分を書くときの、少ないビットの一色の画素。1 ビットの成分だけは半分を足す。
            (Rounding::Nearest | Rounding::Half | Rounding::Span, 2..8) if self.whole && !matches!(self.color, Color::Bits4) => thirty_second,
            (Rounding::Half, _) if matches!(self.color, Color::Bits24) => 0.0,
            _ => 0.5,
        }
    }
}
