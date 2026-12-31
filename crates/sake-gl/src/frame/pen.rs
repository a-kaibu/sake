//! 画素の一つずつの検査と書き込み (はさみ・アルファ・ステンシル・奥行き・混ぜ方・ディザ・ビットの演算・書く成分、kikizake の
//! opengl の draw-*・stencil-*・depth-*・dither-*、Windows 実機)。

use crate::frame::thick::Cell;
use crate::frame::blend::Words;
use crate::shape::loom::Sheeted;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use crate::enable::Cap;
use crate::format::{Color, Depth};
use crate::frame::thick::{Thick, blended_modern, blended_thick, nearest_thick, stored_thick, weighted};
use crate::frame::blend::{Pair, blended, blended_small, byte, dither, logic, passes, rounded};
use crate::frame::cells::{Channels, largest};
use crate::frame::{Bounds, Frame, Plane, fixed_depth, indexed, planes};
use crate::light::Scales;
use crate::number::index_word;
use crate::shape::corner::zip;
use crate::state::Groups;
use crate::texture::cloth::{Cloth, Spot, Worn};

mod write;
pub(crate) mod programmed;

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
    /// いつも四捨五入。プログラムの画素の段の色 (互換パックで測った)。
    Program,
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
    /// [`Pen::cloth`] の後に単位の順に重ねるテクスチャと、今の形でのその座標の平面。
    over: Vec<(Cloth<'a>, Sheeted)>,
    /// プログラムの画素の段。有るときは貼るテクスチャを持たない。
    program: Option<programmed::Programmed<'a>>,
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
        Pen { frame, groups, bounds, channels, planes: planes(format, groups.color.draw), scales: Scales::drawn(format).get(), cloth, over: Vec::new(), program: None }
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
        if self.program.is_some() {
            if self.place(fragment.x, fragment.y).is_some() {
                self.queue(fragment, keeps);
            }
        } else {
            self.write(fragment, keeps);
        }
    }

    /// 色の決まった画素を、検査の順に通して書く。
    fn write(&mut self, fragment: &Fragment, keeps: Keeps) {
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

    /// [`Pen::cloth`] の色に順に重ねるテクスチャを持たせる。
    ///
    /// # 契約
    /// - 後: 平面は [`Pen::lay`] するまで (0, 0) @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn cover(&mut self, over: impl Iterator<Item = Cloth<'a>>) {
        self.over = over.map(|cloth| (cloth, Sheeted::default())).collect();
    }

    /// 重ねるテクスチャの、次に描く形の座標の平面を決める。`plane` は単位の番号を受ける。
    ///
    /// # 契約
    /// - 後: 持たせたテクスチャの平面だけが変わる @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn lay(&mut self, mut plane: impl FnMut(usize) -> Sheeted) {
        for (cloth, held) in &mut self.over {
            *held = plane(cloth.unit);
        }
    }

    /// 重ねるテクスチャ。
    ///
    /// # 契約
    /// - 後: 持たせたもの @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn over(&self) -> impl Iterator<Item = &Cloth<'a>> {
        self.over.iter().map(|(cloth, _)| cloth)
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
        let spot = Spot { x: fragment.x, y: fragment.y, height: self.frame.size().1 };
        let color = if self.over.is_empty() {
            cloth.dressed(color, worn, fragment.figure, spot)
        } else {
            // 霧は色を変える最後の単位の後に掛ける。
            let last = self.over.iter().rposition(|(over, _)| !over.leaves()).map_or(0, |at| at.saturating_add(1));
            let left = |at: usize| if at == last { worn.left } else { None };
            let mut color = cloth.dressed(color, &Worn { left: left(0), ..*worn }, fragment.figure, spot);
            for ((over, plane), at) in self.over.iter().zip(1..) {
                color = over.dressed(color, &Worn { coords: plane.at(Point { x: fragment.x, y: fragment.y }), left: left(at) }, fragment.figure, spot);
            }
            color
        };
        self.put(&Fragment { color, rounding: Rounding::Scaled, ..*fragment });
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
mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
