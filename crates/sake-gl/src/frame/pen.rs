//! 画素の一つずつの検査と書き込み (はさみ・アルファ・ステンシル・奥行き・混ぜ方・ディザ・ビットの演算・書く成分、kikizake の
//! opengl の draw-*・stencil-*・depth-*・dither-*、Windows 実機)。

use crate::frame::thick::Cell;
use crate::frame::blend::Words;
use crate::shape::loom::Sheeted;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use crate::enable::Cap;
use crate::format::{Color, Depth};
use crate::frame::thick::{Thick, blended_modern, blended_thick, stored_thick, weighted};
use crate::frame::blend::{Pair, blended, blended_small, byte, dither, logic, passes, rounded};
use crate::frame::cells::{Channels, largest};
use crate::frame::{Bounds, Frame, Plane, fixed_depth, indexed, planes};
use crate::light::Scales;
use crate::number::index_word;
use crate::shape::corner::zip;
use crate::state::Groups;
use crate::texture::cloth::{Cloth, Worn};

/// 描く画素の奥行き。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Distance {
    /// 窓の奥行き (0 から 1)。
    Window(f32),
    /// 32 ビットの面の固定小数点 (奥行きの画像の要素)。
    Fixed(u64),
    /// 面に置く形にした値 (傾いた多角形と線)。
    Stored(u64),
}

/// 画素を書くときに、前の値のまま残す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keeps {
    /// 無し。
    Nothing,
    /// 面のアルファ。
    Alpha,
    /// 32 ビットの面の、色の無いバイト。
    Spare,
}

/// 32 ビットの面の、色の無いバイトのビット。
const SPARE: u32 = 0xff00_0000;

/// 色の成分を整数にするときの丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 8 ビットの成分は切り捨て、少ない成分は全ての成分を書くとき 1/32 を足して切り捨て、他は四捨五入。一色の多角形と線。
    Nearest,
    /// 8 ビットの成分は切り捨て、少ない成分は四捨五入。画像と点。
    Image,
    /// 1/32 を足して切り捨て。霧や光の掛かった多角形。
    Span,
    /// 8 ビットの成分は四捨五入し (24 ビットの面は切り捨て)、少ない成分は [`Rounding::Nearest`] と同じ。初めの端の色の線。
    Half,
    /// いつも切り捨て。色の変わる線。
    Floor,
    /// 成分の倍率を掛けてある色で、切り捨て。滑らかな形。
    Scaled,
    /// 成分の倍率を掛けてある色で、面の色と重みで混ぜる。滑らかな細い線の速い道。
    Weighted(u8),
}

/// 画素を出す図形の種類。8 ビットの成分で混ぜる道を分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Figure {
    /// 点。
    Point,
    /// 線。
    Line,
    /// 多角形。
    Area,
    /// 画像 (glDrawPixels・glCopyPixels・glBitmap)。
    Image,
}

/// 描く画素。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fragment {
    /// 窓の列。
    pub x: u32,
    /// 窓の行 (下から)。
    pub y: u32,
    /// 色 (番号の面では初めの値が番号)。
    pub color: [f32; 4],
    /// 奥行き。
    pub distance: Distance,
    /// 色の丸め方。
    pub rounding: Rounding,
    /// 図形の種類。
    pub figure: Figure,
}

/// 面 [`Frame`] へ、状態 [`Groups`] の検査を通して画素を書くもの。
#[derive(Debug)]
pub struct Pen<'a> {
    /// 書く面。
    frame: &'a mut Frame,
    /// 状態。
    groups: &'a Groups,
    /// 書いてよい範囲。
    bounds: Bounds,
    /// 色の成分の置き方。
    channels: Channels,
    /// 書く色の面。
    planes: &'static [Plane],
    /// 描く画素の色の、成分の倍率。
    scales: [f32; 4],
    /// 貼るテクスチャ。
    cloth: Option<Cloth<'a>>,
    /// 単位 1 のテクスチャと、今の形でのその座標の平面。[`Pen::cloth`] の後に重ねる。
    over: Option<(Cloth<'a>, Sheeted)>,
}

impl<'a> Pen<'a> {
    /// 状態 `groups` で面 `frame` へ、`cloth` を貼って書くもの。
    ///
    /// # 契約
    /// - 後: はさみの検査が入っていれば、その範囲だけへ書く @test(fragments_pass_every_test)
    #[must_use]
    pub fn new(frame: &'a mut Frame, groups: &'a Groups, cloth: Option<Cloth<'a>>) -> Pen<'a> {
        let (bounds, format) = (writable(frame, groups), frame.format());
        let channels = frame.channels();
        Pen { frame, groups, bounds, channels, planes: planes(format, groups.color.draw), scales: Scales::drawn(format).get(), cloth, over: None }
    }

    /// 書いてよい範囲。
    ///
    /// # 契約
    /// - 後: 面とはさみの重なり。書く色の面が無ければ空 @test(fragments_pass_every_test)
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        if self.planes.is_empty() { Bounds { left: 0, right: 0, bottom: 0, top: 0 } } else { self.bounds }
    }

    /// 状態。
    ///
    /// # 契約
    /// - 後: 作ったときの状態 @test(fragments_pass_every_test)
    #[must_use]
    pub const fn groups(&self) -> &'a Groups {
        self.groups
    }

    /// 窓の点 (x, y) の、書いてよい画素の番号。
    ///
    /// # 契約
    /// - 拒む: [`Pen::bounds`] の外は `None`
    /// - 後: 画素の番号 @test(fragments_pass_every_test)
    const fn place(&self, x: u32, y: u32) -> Option<usize> {
        if self.bounds().contains(Point { x, y }) { self.frame.spot(x, y) } else { None }
    }

    /// ステンシルの値だけを書く (ステンシルの画像)。
    ///
    /// # 契約
    /// - 後: はさみの内側なら、書いてよいビットだけが `value` になる @test(stencil_images_write_only_stencil)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u8))]
    pub(crate) fn put_stencil(&mut self, x: u32, y: u32, value: u8) {
        if let Some(at) = self.place(x, y) {
            self.frame.write_stencil(at, value, self.groups.stencil.write);
        }
    }

    /// 画素 `fragment` を、検査の順に通して書く。
    ///
    /// # 契約
    /// - 後: 検査に落ちた画素の色と奥行きは変わらない。ステンシルは落ちた所の演算を受ける @test(fragments_pass_every_test)
    pub fn put(&mut self, fragment: &Fragment) {
        self.shade(fragment, Keeps::Nothing);
    }

    /// 画素 `fragment` を [`Pen::put`] と同じに書き、面のアルファは残す。GDI の線で描く道。
    ///
    /// # 契約
    /// - 後: 色と奥行きとステンシルは [`Pen::put`] と同じで、アルファは変わらない @test(kept_alpha_is_not_written)
    pub fn put_keeping_alpha(&mut self, fragment: &Fragment) {
        self.shade(fragment, Keeps::Alpha);
    }

    /// 画素 `fragment` を [`Pen::put`] と同じに書き、32 ビットの面の色の無いバイトは残す。テクスチャを貼る速い道。
    ///
    /// # 契約
    /// - 後: 赤・緑・青と奥行きとステンシルは [`Pen::put`] と同じ @test(spans_keep_the_spare_byte)
    pub(crate) fn put_span(&mut self, fragment: &Fragment) {
        self.shade(fragment, Keeps::Spare);
    }

    /// 画素 `fragment` を、検査の順に通して書く。`keeps` の所は変えない。
    ///
    /// # 契約
    /// - 後: 検査に落ちた画素の色と奥行きは変わらない @test(fragments_pass_every_test)
    fn shade(&mut self, fragment: &Fragment, keeps: Keeps) {
        let Some(at) = self.place(fragment.x, fragment.y) else { return };
        if !self.alpha_passes(fragment) || !self.buffers_pass(at, fragment.distance) {
            return;
        }
        if indexed(self.frame.format) {
            self.write_index(at, fragment);
        } else {
            self.write_color(at, fragment, keeps);
        }
    }

    /// 貼るテクスチャ。
    ///
    /// # 契約
    /// - 拒む: 貼るテクスチャが無ければ `None`
    /// - 後: 作ったときのもの @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub const fn cloth(&self) -> Option<&Cloth<'a>> {
        self.cloth.as_ref()
    }

    /// [`Pen::cloth`] の色に重ねる、単位 1 のテクスチャを持たせる。
    ///
    /// # 契約
    /// - 後: 平面は [`Pen::lay`] するまで (0, 0) @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn cover(&mut self, over: Option<Cloth<'a>>) {
        self.over = over.map(|cloth| (cloth, Sheeted::default()));
    }

    /// 単位 1 のテクスチャがあれば、次に描く形の座標の平面を決める。
    ///
    /// # 契約
    /// - 後: 持たせたテクスチャの平面だけが変わる @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn lay(&mut self, plane: impl FnOnce() -> Sheeted) {
        if let Some((_, held)) = &mut self.over {
            *held = plane();
        }
    }

    /// 単位 1 のテクスチャを重ねるなら、そのテクスチャ。
    ///
    /// # 契約
    /// - 後: 持たせたもの @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    #[must_use]
    pub(crate) fn over(&self) -> Option<&Cloth<'a>> {
        self.over.as_ref().map(|(cloth, _)| cloth)
    }

    /// 画素 `fragment` に、`worn` の所のテクスチャを貼って書く。
    ///
    /// # 契約
    /// - 後: 貼るものか所が無ければ [`Pen::put`]。倍率を掛けていない色は 0 から 1 に止めてから掛ける @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    pub(crate) fn put_on(&mut self, fragment: &Fragment, worn: Option<&Worn>) {
        let (Some(cloth), Some(worn)) = (&self.cloth, worn) else {
            self.put(fragment);
            return;
        };
        let color = if fragment.rounding == Rounding::Scaled { fragment.color } else { zip(fragment.color, self.scales, |part, scale| part.clamp(0.0, 1.0) * scale) };
        let color = match &self.over {
            None => cloth.dressed(color, worn, fragment.figure),
            Some((over, plane)) => {
                // 霧は色を変える最後の単位の後に掛ける。
                let (first, last) = if over.leaves() { (worn.left, None) } else { (None, worn.left) };
                let under = cloth.dressed(color, &Worn { left: first, ..*worn }, fragment.figure);
                over.dressed(under, &Worn { coords: plane.at(Point { x: fragment.x, y: fragment.y }), left: last }, fragment.figure)
            }
        };
        self.put(&Fragment { color, rounding: Rounding::Scaled, ..*fragment });
    }

    /// アルファの検査を通るか。
    ///
    /// # 契約
    /// - 後: 検査が切れているか、8 ビットに四捨五入したアルファが、切り捨てた基準との比べ方を通れば真 @test(fragments_pass_every_test)
    fn alpha_passes(&self, fragment: &Fragment) -> bool {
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
    fn buffers_pass(&mut self, at: usize, distance: Distance) -> bool {
        let state = &self.groups.stencil;
        let tested = self.groups.enables.has(Cap::StencilTest);
        let [failed, behind, passed] = state.operations;
        if tested && !passes(state.compare, u64::from(state.reference & state.mask), u64::from(self.frame.stencil_at(at) & state.mask)) {
            self.frame.step_stencil(at, failed, *state);
            return false;
        }
        if self.groups.enables.has(Cap::DepthTest) {
            let depth = self.frame.format.depth;
            let value = match (distance, depth) {
                (Distance::Fixed(value), Depth::Bits32) | (Distance::Stored(value), _) => value,
                (Distance::Fixed(value), Depth::Bits16) => fixed_depth(super::depth_value(value, Depth::Bits32), depth),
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
    fn write_index(&mut self, at: usize, fragment: &Fragment) {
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
    fn write_color(&mut self, at: usize, fragment: &Fragment, keeps: Keeps) {
        let thick = matches!(fragment.rounding, Rounding::Scaled | Rounding::Weighted(_));
        let color = if thick { fragment.color } else { fragment.color.map(|channel| channel.clamp(0.0, 1.0)) };
        let [red_bits, green_bits, blue_bits] = self.channels.bits();
        let held_alpha = self.frame.alpha_at(at);
        let bits = [red_bits, green_bits, blue_bits, held_alpha.map(|_| 8).absent(Absent::NotFound, 0)];
        let state = &self.groups.color;
        let small = red_bits < 8;
        let threshold = (small && self.groups.enables.has(Cap::Dither)).then(|| dither(fragment.x, self.frame.down(fragment.y)));
        let written = state.mask.map(|mask| mask != 0);
        let storing = Storing { rounding: fragment.rounding, threshold, color: self.frame.format.color, whole: written == [true; 4] };
        let blending = self.groups.enables.has(Cap::Blend);
        let drawn = (!blending).then(|| if thick { stored_thick(color, bits, threshold) } else { storing.stored(color, bits) });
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
                    Rounding::Nearest | Rounding::Half | Rounding::Image | Rounding::Span | Rounding::Floor => {}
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
struct Storing {
    /// 画素の丸め方。
    rounding: Rounding,
    /// ディザの値 (掛けなければ `None`)。
    threshold: Option<f32>,
    /// 面の色のビット。
    color: Color,
    /// 全ての成分を書くか。
    whole: bool,
}

impl Storing {
    /// 0 から 1 の色 `color` の、ビット数 `bits` の成分。
    ///
    /// # 契約
    /// - 後: 成分ごとの最も大きい値を掛け、面と画素の丸め方で足す値を足して切り捨てた値。無い成分は 0 @test(colors_are_rounded_as_measured)
    fn stored(&self, color: [f32; 4], bits: [u8; 4]) -> [u8; 4] {
        let [red, green, blue, alpha] = color;
        let [red_bits, green_bits, blue_bits, alpha_bits] = bits;
        let one = |value: f32, bits: u8| byte(value * f32::from(largest(bits)) + self.added(bits));
        [one(red, red_bits), one(green, green_bits), one(blue, blue_bits), one(alpha, alpha_bits)]
    }

    /// ビット数 `bits` の成分を切り捨てる前に足す値。
    ///
    /// # 契約
    /// - 後: ディザの値、0、1/32、半分のどれか。8 ビットの成分に半分は足さない @test(colors_are_rounded_as_measured)
    fn added(&self, bits: u8) -> f32 {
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

/// 状態 `groups` で面 `frame` の書いてよい範囲。
///
/// # 契約
/// - 後: 面の全て。はさみの検査が入っていれば、その範囲との重なり @test(fragments_pass_every_test)
#[must_use]
pub fn writable(frame: &Frame, groups: &Groups) -> Bounds {
    let whole = frame.bounds();
    if groups.enables.has(Cap::ScissorTest) { whole.within(groups.scissor) } else { whole }
}

#[cfg(test)]
mod tests {
    use crate::frame::scene;
    use sake_geom::Size;
    use super::{Distance, Figure, Fragment, Pen, Rounding, Storing};
    use crate::enable::Cap;
    use crate::format::{Color, Format, Number};
    use crate::frame::{Frame, Plane};
    use crate::names::{Compare, DestFactor, LogicOp, Side, SourceFactor, StencilOp};
    use crate::state::{Area, Groups};

    fn format(number: u32) -> Format {
        Number::new(number).unwrap().format()
    }

    fn start(number: u32) -> (Frame, Groups) {
        scene(format(number), Size { width: 4, height: 4 })
    }

    fn dot(x: u32, y: u32, color: [f32; 4]) -> Fragment {
        Fragment { x, y, color, distance: Distance::Window(0.5), rounding: Rounding::Nearest, figure: Figure::Area }
    }

    const WHITE: [f32; 4] = [1.0; 4];

    #[test]
    fn spans_keep_the_spare_byte() {
        let (mut frame, groups) = start(1);
        if let Some(held) = frame.pixels_mut(Plane::Front).get_mut(0) {
            *held = 0x8c6f_5235;
        }
        Pen::new(&mut frame, &groups, None).put_span(&dot(0, 0, WHITE));
        assert_eq!(frame.pixels_mut(Plane::Front).first().map(|held| held & super::SPARE), Some(0x8c00_0000));
    }

    #[test]
    fn fragments_pass_every_test() {
        let (mut frame, mut groups) = start(1);
        groups.enables.switch(Cap::ScissorTest, true);
        groups.scissor = Area { x: 1, y: 1, width: 1, height: 1 };
        groups.enables.switch(Cap::AlphaTest, true);
        groups.color.alpha = (Compare::Greater, 0.5);
        groups.enables.switch(Cap::StencilTest, true);
        groups.stencil.compare = Compare::Equal;
        groups.stencil.reference = 0;
        groups.stencil.operations = [StencilOp::Invert, StencilOp::Incr, StencilOp::Decr];
        groups.enables.switch(Cap::DepthTest, true);
        frame.depth.fill(1 << 31);
        let mut pen = Pen::new(&mut frame, &groups, None);
        assert_eq!((pen.bounds().left, pen.bounds().right, pen.groups().scissor.x), (1, 2, 1));
        // はさみの外、薄すぎるアルファ、奥 (ステンシルが 1 になる)、ステンシルが違う (反転する)。
        pen.put(&dot(0, 0, WHITE));
        pen.put(&dot(1, 1, [1.0, 1.0, 1.0, 0.25]));
        assert_eq!(pen.frame.stencil_at(5), 0);
        pen.put(&dot(1, 1, WHITE));
        assert_eq!((pen.frame.stencil_at(5), pen.frame.depth_at(5)), (1, 1 << 31));
        pen.put(&dot(1, 1, WHITE));
        assert_eq!(pen.frame.stencil_at(5), 0xfe);
        assert!(frame.pixels(Plane::Front).iter().all(|raw| *raw == 0));
        frame.stencil.fill(0);
        groups.stencil.operations = [StencilOp::Keep; 3];
        Pen::new(&mut frame, &groups, None).put(&Fragment { distance: Distance::Window(0.25), ..dot(1, 1, WHITE) });
        assert_eq!((frame.pixels(Plane::Front).iter().filter(|raw| **raw == 0x00ff_ffff).count(), frame.depth_at(5)), (1, 1 << 30));
        groups.color.draw = Side::None;
        assert!(Pen::new(&mut frame, &groups, None).bounds().is_empty());
    }

    #[test]
    fn stencil_images_write_only_stencil() {
        let (mut frame, mut groups) = start(1);
        groups.stencil.write = 0xf0;
        Pen::new(&mut frame, &groups, None).put_stencil(3, 0, 0xab);
        Pen::new(&mut frame, &groups, None).put_stencil(4, 0, 0xab);
        assert_eq!((frame.stencil_at(3), frame.stencil.iter().filter(|value| **value != 0).count()), (0xa0, 1));
    }

    #[test]
    fn indexes_are_written_through_the_mask() {
        let (mut frame, mut groups) = start(29);
        groups.color.index_mask = 0x3c;
        Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [255.9, 0.0, 0.0, 0.0]));
        assert_eq!(frame.line(Plane::Front, 0).first(), Some(&0x3c));
        groups.enables.switch(Cap::IndexLogicOp, true);
        groups.color.logic = LogicOp::Xor;
        Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [4.0, 0.0, 0.0, 0.0]));
        assert_eq!(frame.line(Plane::Front, 0).first(), Some(&0x38));
    }

    #[test]
    fn kept_alpha_is_not_written() {
        let (mut frame, groups) = start(5);
        Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.0, 0.0, 0.0, 0.25]));
        let written = frame.alpha_at(0);
        Pen::new(&mut frame, &groups, None).put_keeping_alpha(&dot(0, 0, [1.0, 1.0, 1.0, 1.0]));
        assert_eq!((frame.alpha_at(0), frame.line(Plane::Front, 0).first()), (written, Some(&0x00ff_ffff)));
    }

    #[test]
    fn colors_are_rounded_as_measured() {
        let stored = |rounding, color, whole| Storing { rounding, threshold: None, color, whole }.stored([0.5, 0.25, 0.75, 0.5], if color == Color::Bits16 { [5, 5, 5, 8] } else { [8, 8, 8, 0] });
        assert_eq!(stored(Rounding::Nearest, Color::Bits32, true), [127, 63, 191, 0]);
        assert_eq!(stored(Rounding::Nearest, Color::Bits24, true), [127, 63, 191, 0]);
        assert_eq!(stored(Rounding::Image, Color::Bits32, true), [127, 63, 191, 0]);
        assert_eq!(stored(Rounding::Nearest, Color::Bits16, true), [15, 7, 23, 127]);
        assert_eq!(stored(Rounding::Nearest, Color::Bits16, false), [16, 8, 23, 127]);
        assert_eq!(stored(Rounding::Image, Color::Bits16, true), [16, 8, 23, 127]);
        // 混ぜて、書かない成分とビットの演算を通す。
        let (mut frame, mut groups) = start(5);
        groups.enables.switch(Cap::Blend, true);
        groups.color.blend = (SourceFactor::One, DestFactor::One);
        groups.color.mask = [1, 0, 1, 1];
        for _ in 0..2 {
            Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.25, 1.0, 0.0, 0.25]));
        }
        assert_eq!((frame.line(Plane::Front, 0).first(), frame.alpha_at(0)), (Some(&0x007e_0000), Some(126)));
        groups.enables.switch(Cap::ColorLogicOp, true);
        groups.color.logic = LogicOp::Set;
        Pen::new(&mut frame, &groups, None).put(&dot(0, 0, [0.0; 4]));
        assert_eq!((frame.line(Plane::Front, 0).first(), frame.alpha_at(0)), (Some(&0x00ff_00ff), Some(255)));
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use sake_geom::Size;
    use proptest::prelude::*;

    use super::{Pen, writable};
    use crate::enable::Cap;
    use crate::format::Number;
    use crate::frame::Frame;
    use crate::state::{Area, Groups};

    proptest! {
        /// はさみの検査の範囲は面からはみ出ず、ペンの範囲と同じ。
        #[test]
        fn pens_write_inside_the_scissor(x in -20i32..30, y in -20i32..30, width in 0u32..30, height in 0u32..30, scissored in any::<bool>()) {
            let format = Number::new(1).unwrap().format();
            let mut frame = Frame::new(format, Size { width: 8, height: 8 });
            let mut groups = Groups::new(format, Size { width: 8, height: 8 });
            groups.scissor = Area { x, y, width, height };
            groups.enables.switch(Cap::ScissorTest, scissored);
            let bounds = writable(&frame, &groups);
            let whole = frame.bounds();
            prop_assert!(bounds.left >= whole.left && bounds.bottom >= whole.bottom);
            prop_assert!(bounds.left >= bounds.right || bounds.right <= whole.right);
            prop_assert!(bounds.bottom >= bounds.top || bounds.top <= whole.top);
            if !scissored {
                prop_assert_eq!(bounds, whole);
            }
            prop_assert_eq!(Pen::new(&mut frame, &groups, None).bounds(), bounds);
        }
    }
}
