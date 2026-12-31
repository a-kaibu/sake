//! 論理の座標から装置の座標への写像: マッピングモード・伸幅・原点・世界の変換 (guest/gdixform.golden と kikizake の
//! GDI.MAP・GDI.XFORM)。

mod points;

mod setting;

mod kinds;

pub use self::kinds::{Mode, Graphics, Side, Bits, Modify, Scaled};

use std::num::NonZeroU32;

use sake_save::Save;
use sake_num::{Absent, Clamped, OrAbsent as _, Ratio};

use super::arc::wrap_i32;
use crate::geom::{Point, Size};
use crate::single::narrow;

/// 世界の変換。並びは XFORM の eM11・eM12・eM21・eM22・eDx・eDy。
pub type Matrix = [f32; 6];

/// 単位の変換。
pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// 二つの変換を続けて掛けたもの (`first` の後に `then`)。
#[must_use]
pub fn combine(first: Matrix, then: Matrix) -> Matrix {
    let [a, b, c, d, x, y] = first;
    let [e, f, g, h, u, v] = then;
    [a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h, x * e + y * g + u, x * f + y * h + v]
}

/// 整数に最も近い単精度の値 (中央は仮数が偶数の方)。
fn single(value: i32) -> f32 {
    narrow(f64::from(value))
}

/// 単精度の値を最も近い整数 (中央は 0 から遠い側) にする GDI の変換。32 ビットを越えた桁は落とし、2 の 32 乗からは 0 (guest/mapbig.golden)。
fn fixed(value: f32) -> i32 {
    let rounded = f64::from(value).abs().round();
    if rounded >= 4_294_967_296.0 {
        return 0;
    }
    let magnitude = wrap_i32(crate::single::floor_i64(rounded));
    if value < 0.0 { magnitude.wrapping_neg() } else { magnitude }
}

/// 整数の値を持つ倍精度を、32 ビットの端で止めた整数にする。
fn whole(value: f64) -> i32 {
    crate::single::floor_i32(value)
}

/// DC の写像の状態。
#[derive(Clone, Copy, Debug, Save)]
pub struct Mapping {
    mode: Mode,
    graphics: Graphics,
    window_ext: (i32, i32),
    viewport_ext: (i32, i32),
    window_org: (i32, i32),
    viewport_org: (i32, i32),
    world: Matrix,
    /// 32 ビットの GDI が次の点を切り捨てる (写像を変えた後に LPtoDP か掛け合わせがあった)。
    warm: bool,
    /// 世界の変換を置き換えたか、掛け合わせたことがある。
    worn: bool,
    /// 伸幅かモードを変えてから、まだ写像を読んでいない (GDI.MAP.ISOTROPIC)。
    unsettled: bool,
}

/// 単精度の値はビット列で比べる。
impl PartialEq for Mapping {
    fn eq(&self, other: &Mapping) -> bool {
        let key = |map: &Mapping| (map.mode, map.graphics, [map.window_ext, map.viewport_ext, map.window_org, map.viewport_org], map.world.map(f32::to_bits), map.warm, map.worn, map.unsettled);
        key(self) == key(other)
    }
}

impl Eq for Mapping {}

impl Default for Mapping {
    fn default() -> Mapping {
        Mapping::INITIAL
    }
}

impl Mapping {
    /// 作った DC の写像: MM_TEXT、GM_COMPATIBLE、伸幅 1、原点 0、単位の世界の変換。
    pub const INITIAL: Mapping = Mapping { mode: Mode::Text, graphics: Graphics::Compatible, window_ext: (1, 1), viewport_ext: (1, 1), window_org: (0, 0), viewport_org: (0, 0), world: IDENTITY, warm: false, worn: false, unsettled: false };

    /// 装置の座標を `by` だけずらした写像 (子のウィンドウの DC が親の面へ描くとき)。
    ///
    /// # 契約
    /// - 後: どの点の写り先も、元の写り先に `by` を足した点 @test(a_displaced_map_moves_every_point)
    #[must_use]
    pub const fn displaced(mut self, by: Point<i32>) -> Mapping {
        let (x, y) = self.viewport_org;
        self.viewport_org = (x.wrapping_add(by.x), y.wrapping_add(by.y));
        self
    }

    /// マッピングモード。
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// グラフィックスモード。
    #[must_use]
    pub const fn graphics(&self) -> Graphics {
        self.graphics
    }

    /// 世界の変換。
    #[must_use]
    pub const fn world(&self) -> Matrix {
        self.world
    }

    /// 原点。
    #[must_use]
    pub const fn origin(&self, side: Side) -> Point<i32> {
        let (x, y) = match side {
            Side::Window => self.window_org,
            Side::Viewport => self.viewport_org,
        };
        Point { x, y }
    }

    /// MM_ISOTROPIC の論理の一単位が縦横で同じになるよう、片方を最も近い整数へ縮めたビューポートの伸幅。
    fn shrunk(&self) -> (i32, i32) {
        let (x, y) = self.viewport_ext;
        let across = f64::from(x) / f64::from(self.window_ext.0);
        let down = f64::from(y) / f64::from(self.window_ext.1);
        let near = |value: f64| whole(value + 0.5);
        if across.abs() > down.abs() { (near(f64::from(x) * (down / across).abs()), y) } else { (x, near(f64::from(y) * (across / down).abs())) }
    }

    /// 効いているビューポートの伸幅。
    fn effective(&self) -> (i32, i32) {
        if self.mode == Mode::Isotropic && self.unsettled { self.shrunk() } else { self.viewport_ext }
    }

    /// 点の写像に使うビューポートの伸幅: MM_ISOTROPIC は、置かれた伸幅をもう一度 y だけ縮める (GDI.MAP.ISOPOINTS)。
    fn for_points(&self) -> (i32, i32) {
        let effective = self.effective();
        if self.mode != Mode::Isotropic || self.unsettled {
            return effective;
        }
        let again = self.shrunk();
        if again.0 == effective.0 { again } else { effective }
    }

    /// 写像を読む: MM_ISOTROPIC の縮めた伸幅は、変えた後に初めて読む時に置かれる (GDI.MAP.ISOTROPIC)。
    ///
    /// # 契約
    /// - 後: 以後の変更は縮めた伸幅から始まる @test(isotropic_extents_shrink_when_read)
    pub fn settle(&mut self) {
        if self.unsettled {
            self.viewport_ext = self.effective();
            self.unsettled = false;
        }
    }

    /// 読んだ伸幅。
    pub fn extent(&mut self, side: Side) -> Size<i32> {
        self.settle();
        let (width, height) = match side {
            Side::Window => self.window_ext,
            Side::Viewport => self.viewport_ext,
        };
        Size { width, height }
    }

    /// 写像が平行移動だけなら、その量。画素ごとの丸めが無いので、どの描画もこの量を足せばよい。
    ///
    /// # 契約
    /// - 後: `Some` なら [`Mapping::to_device`] はどの点も量を足した点 @test(a_shift_is_what_the_points_do)
    #[must_use]
    pub fn shift(&self) -> Option<Point<i64>> {
        let plain = self.world == IDENTITY && self.window_ext == self.effective() && self.window_ext == self.for_points();
        plain.then(|| {
            let axis = |viewport: i32, window: i32| i64::from(viewport).saturating_sub(i64::from(window));
            Point { x: axis(self.viewport_org.0, self.window_org.0), y: axis(self.viewport_org.1, self.window_org.1) }
        })
    }

    /// GM_COMPATIBLE の写像が、縦横同じ 2 以上の整数倍の拡大と平行移動だけなら、その倍率。どの論理の点も装置の画素の上に写り、CreatePen の
    /// ペンは太さを倍率倍した装置のペンと同じ画素を引く (CI の Windows の guest/penmap.golden)。
    ///
    /// # 契約
    /// - 後: `Some(k)` なら k は 2 以上で、点の差は k 倍になる @test(a_magnification_scales_every_difference)
    #[must_use]
    pub fn magnification(&self) -> Option<NonZeroU32> {
        if self.graphics != Graphics::Compatible || self.world != IDENTITY || self.effective() != self.for_points() {
            return None;
        }
        let axis = |viewport: i32, window: i32| if viewport.checked_rem(window)? == 0 { viewport.checked_div(window) } else { None };
        let (across, down) = (axis(self.for_points().0, self.window_ext.0)?, axis(self.for_points().1, self.window_ext.1)?);
        NonZeroU32::new(u32::try_from(across).ok()?).filter(|times| across == down && times.get() > 1)
    }

    /// 世界の変換が回転も傾けもしないか。
    #[must_use]
    pub fn upright(&self) -> bool {
        self.world[1] == 0.0 && self.world[2] == 0.0
    }

    /// 世界の変換があるか。
    #[must_use]
    pub fn worldly(&self) -> bool {
        self.world != IDENTITY
    }

    /// x の伸びが 3/2 倍以上か。幅 1 のペンは、この伸びから太らせた形になる (GDI.MAP.DRAWADV)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(isotropic_extents_shrink_when_read)
    #[must_use]
    pub fn stretches_across(&self) -> bool {
        if self.worldly() {
            let Some([a, b, c, d, ..]) = self.device_matrix().map(|matrix| matrix.map(f64::from)) else {
                return true;
            };
            return (a * a + b * b).max(c * c + d * d) >= 2.25;
        }
        let extent = i64::from(self.for_points().0).saturating_abs();
        extent.saturating_mul(2) >= i64::from(self.window_ext.0).saturating_abs().saturating_mul(3)
    }

    /// LPtoDP の後: 32 ビットの GDI は同じ写像の次の点を切り捨てる。
    pub const fn warm(&mut self) {
        self.warm = true;
    }

    /// ページの写像 (伸幅) が、左右と上下をそれぞれ裏返すか。
    #[must_use]
    pub(super) const fn page_mirrors(&self) -> (bool, bool) {
        (self.window_ext.0.is_negative() != self.viewport_ext.0.is_negative(), self.window_ext.1.is_negative() != self.viewport_ext.1.is_negative())
    }

    /// 世界の変換を置き換えたか、掛け合わせたことがある。単位に戻しても GM_COMPATIBLE に戻しても残り、図形の箱の取り方を変える
    /// (guest/pathstate.golden)。
    #[must_use]
    pub const fn worn(&self) -> bool {
        self.worn
    }
}

#[cfg(test)]
mod displaced;
#[cfg(test)]
mod tests;
