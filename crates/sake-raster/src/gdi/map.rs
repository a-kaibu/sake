//! 論理の座標から装置の座標への写像: マッピングモード・伸幅・原点・世界の変換 (guest/gdixform.golden と kikizake の
//! GDI.MAP・GDI.XFORM)。

use sake_save::Save;
use sake_num::{Absent, Clamped, OrAbsent as _};

use super::arc::wrap_i32;
use crate::geom::{Point, Size};
use crate::single::narrow;

/// 世界の変換。並びは XFORM の eM11・eM12・eM21・eM22・eDx・eDy。
pub type Matrix = [f32; 6];

/// 単位の変換。
pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// マッピングモード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Mode {
    /// MM_TEXT。
    #[save(1)]
    Text,
    /// MM_LOMETRIC (0.1 mm)。
    #[save(2)]
    LoMetric,
    /// MM_HIMETRIC (0.01 mm)。
    #[save(3)]
    HiMetric,
    /// MM_LOENGLISH (0.01 インチ)。
    #[save(4)]
    LoEnglish,
    /// MM_HIENGLISH (0.001 インチ)。
    #[save(5)]
    HiEnglish,
    /// MM_TWIPS (1/1440 インチ)。
    #[save(6)]
    Twips,
    /// MM_ISOTROPIC。
    #[save(7)]
    Isotropic,
    /// MM_ANISOTROPIC。
    #[save(8)]
    Anisotropic,
}

impl Mode {
    /// 番号 1 から 8 のモード。
    #[must_use]
    pub const fn new(number: u32) -> Option<Mode> {
        Some(match number {
            1 => Mode::Text,
            2 => Mode::LoMetric,
            3 => Mode::HiMetric,
            4 => Mode::LoEnglish,
            5 => Mode::HiEnglish,
            6 => Mode::Twips,
            7 => Mode::Isotropic,
            8 => Mode::Anisotropic,
            _ => return None,
        })
    }

    /// モードの番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Mode::Text => 1,
            Mode::LoMetric => 2,
            Mode::HiMetric => 3,
            Mode::LoEnglish => 4,
            Mode::HiEnglish => 5,
            Mode::Twips => 6,
            Mode::Isotropic => 7,
            Mode::Anisotropic => 8,
        }
    }

    /// 切り替えたときに伸幅を画面の大きさから決めるモードの、画面の一インチに当たる論理の長さ。MM_ISOTROPIC は MM_LOMETRIC の
    /// 伸幅から始まる。伸幅を変えないモードと MM_TEXT なら `None`。
    const fn per_inch(self) -> Option<i64> {
        match self {
            Mode::LoMetric | Mode::Isotropic => Some(254),
            Mode::HiMetric => Some(2540),
            Mode::LoEnglish => Some(100),
            Mode::HiEnglish => Some(1000),
            Mode::Twips => Some(1440),
            Mode::Text | Mode::Anisotropic => None,
        }
    }

    /// 伸幅をアプリが決めるモードか。
    #[must_use]
    pub const fn free(self) -> bool {
        matches!(self, Mode::Isotropic | Mode::Anisotropic)
    }
}

/// グラフィックスモード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Graphics {
    /// GM_COMPATIBLE。
    #[save(1)]
    Compatible,
    /// GM_ADVANCED。
    #[save(2)]
    Advanced,
}

/// ウィンドウ (論理) かビューポート (装置) か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// ウィンドウ。
    Window,
    /// ビューポート。
    Viewport,
}

/// 点を 28.4 へ丸める向き。32 ビットの GDI は、同じ写像で二度目からの LPtoDP で 0 の側へ切り捨てる (GDI.MAP.ROUNDX86)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bits {
    /// 32 ビットのプログラム。
    Narrow,
    /// 64 ビットのプログラム。
    Wide,
}

/// ModifyWorldTransform の掛け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modify {
    /// MWT_IDENTITY。
    Reset,
    /// MWT_LEFTMULTIPLY。
    Before,
    /// MWT_RIGHTMULTIPLY。
    After,
}

/// 掛ける比 `num / den`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    /// 分子。
    pub num: i32,
    /// 分母。
    pub den: i32,
}

/// Scale*ExtEx の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaled {
    /// 成功。前の伸幅。
    Done(Size<i32>),
    /// 失敗して何も変えない。ウィンドウは前の伸幅を書かない。
    Refused,
}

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
    #[save(1)]
    mode: Mode,
    #[save(2)]
    graphics: Graphics,
    #[save(3)]
    window_ext: (i32, i32),
    #[save(4)]
    viewport_ext: (i32, i32),
    #[save(5)]
    window_org: (i32, i32),
    #[save(6)]
    viewport_org: (i32, i32),
    #[save(7)]
    world: Matrix,
    /// 32 ビットの GDI が次の点を切り捨てる (写像を変えた後に LPtoDP か掛け合わせがあった)。
    #[save(8)]
    warm: bool,
    /// 世界の変換を置き換えたか、掛け合わせたことがある。
    #[save(9)]
    worn: bool,
    /// 伸幅かモードを変えてから、まだ写像を読んでいない (GDI.MAP.ISOTROPIC)。
    #[save(10)]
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

    /// 原点を置き、前の原点を返す。
    pub const fn set_origin(&mut self, side: Side, to: Point<i32>) -> Point<i32> {
        self.warm = false;
        let slot = match side {
            Side::Window => &mut self.window_org,
            Side::Viewport => &mut self.viewport_org,
        };
        let (x, y) = std::mem::replace(slot, (to.x, to.y));
        Point { x, y }
    }

    /// 原点を動かし、前の原点を返す。
    pub const fn offset_origin(&mut self, side: Side, by: Point<i32>) -> Point<i32> {
        let Point { x, y } = self.origin(side);
        self.set_origin(side, Point { x: x.wrapping_add(by.x), y: y.wrapping_add(by.y) })
    }

    /// マッピングモードを変え、前のモードを返す。固定のモードの伸幅は、画面の画素の大きさ `screen` (96 dpi) をモードの
    /// 単位にした長さで、装置の y は上向き (GDI.MAP.METRIC)。
    ///
    /// # 契約
    /// - 後: MM_TEXT は伸幅 1、固定のモードと MM_ISOTROPIC は画面の大きさ、MM_ANISOTROPIC は伸幅を保つ @test(fixed_modes_measure_the_screen)
    pub fn set_mode(&mut self, mode: Mode, screen: Size<i32>) -> Mode {
        self.warm = false;
        self.unsettled = true;
        if let Some(units) = mode.per_inch() {
            let logical = |pixels: i32| {
                let scaled = i64::from(pixels).saturating_mul(units).saturating_mul(2).saturating_add(96);
                i32::clamped(scaled.checked_div_euclid(192).absent(Absent::DividedByZero, 0))
            };
            self.window_ext = (logical(screen.width), logical(screen.height));
            self.viewport_ext = (screen.width, screen.height.saturating_neg());
        } else if mode == Mode::Text {
            self.window_ext = (1, 1);
            self.viewport_ext = (1, 1);
        }
        std::mem::replace(&mut self.mode, mode)
    }

    /// グラフィックスモードを変え、前のモードを返す。世界の変換は残る (GDI.XFORM.GMODE)。
    pub const fn set_graphics(&mut self, graphics: Graphics) -> Graphics {
        self.warm = false;
        std::mem::replace(&mut self.graphics, graphics)
    }

    /// 伸幅を置く。成功なら前の伸幅。固定のモードは伸幅を変えずに成功する。0 の伸幅はどちらも変えず、MM_ISOTROPIC と
    /// MM_ANISOTROPIC のウィンドウは拒んで前の伸幅を `Err` に、MM_ANISOTROPIC のビューポートは成功にする
    /// (GDI.MAP.FIXEDEXT・GDI.MAP.ZEROEXT、guest/gdixform.golden)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(extents_change_only_in_the_free_modes)
    pub fn set_extent(&mut self, side: Side, to: Size<i32>) -> Result<Size<i32>, Size<i32>> {
        self.warm = false;
        let zero = to.width == 0 || to.height == 0;
        let mode = self.mode;
        let slot = match side {
            Side::Window => &mut self.window_ext,
            Side::Viewport => &mut self.viewport_ext,
        };
        let before = Size { width: slot.0, height: slot.1 };
        if zero && (mode == Mode::Isotropic || mode == Mode::Anisotropic && side == Side::Window) {
            return Err(before);
        }
        if mode.free() && !zero {
            *slot = (to.width, to.height);
        }
        self.unsettled = true;
        Ok(before)
    }

    /// 伸幅の幅と高さを、それぞれ `by` の比の倍 (0 へ切り捨て) にする。固定のモードは何も変えずに成功する。
    ///
    /// # 契約
    /// - 後: 四つの数のどれかが 0 か、結果が 0 か 32 ビットに収まらなければ `Refused` @test(scaling_truncates_and_refuses_zero)
    pub fn scale_extent(&mut self, side: Side, by: Size<Ratio>) -> Scaled {
        self.warm = false;
        let before = self.extent(side);
        if !self.mode.free() {
            return Scaled::Done(before);
        }
        let scale = |value: i32, Ratio { num, den }: Ratio| {
            if num == 0 {
                return None;
            }
            let scaled = i64::from(value).saturating_mul(i64::from(num)).checked_div(i64::from(den))?;
            i32::try_from(scaled).ok().filter(|&result| result != 0)
        };
        let (Some(x), Some(y)) = (scale(before.width, by.width), scale(before.height, by.height)) else {
            return Scaled::Refused;
        };
        match side {
            Side::Window => self.window_ext = (x, y),
            Side::Viewport => self.viewport_ext = (x, y),
        }
        self.unsettled = true;
        Scaled::Done(before)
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

    /// 世界の変換と伸幅と原点を合わせた単精度の行列 (GDI.XFORM.WORLDPOINT)。
    fn device_matrix(&self) -> Option<Matrix> {
        let extent = self.for_points();
        if self.window_ext.0 == 0 || self.window_ext.1 == 0 {
            return None;
        }
        let (across, down) = (single(extent.0) / single(self.window_ext.0), single(extent.1) / single(self.window_ext.1));
        let [a, b, c, d, x, y] = self.world;
        let left = single(self.viewport_org.0) - single(self.window_org.0) * across;
        let top = single(self.viewport_org.1) - single(self.window_org.1) * down;
        Some([a * across, b * down, c * across, d * down, x * across + left, y * down + top])
    }

    /// 次の点を切り捨てるか。
    fn truncates(&self, bits: Bits) -> bool {
        self.warm && bits == Bits::Narrow
    }

    /// 伸縮も回転もない写像なら、原点の分の 28.4 のずれ。
    fn slide(&self) -> Option<(i32, i32)> {
        let [a, b, c, d, x, y] = self.device_matrix()?;
        ([a, b, c, d] == [1.0, 0.0, 0.0, 1.0]).then(|| (fixed(x * 16.0), fixed(y * 16.0)))
    }

    /// 論理の点の装置の点 (LPtoDP)。32 ビットに入らない分は折り返す。
    ///
    /// # 契約
    /// - 後: [`Mapping::to_fixed`] の点を、中央を上へ画素にする。伸縮も回転もなければ、点に画素のずれを足す @test(points_follow_the_measured_rounding) @test(sake::guests mapbig::the_default_host_matches_windows)
    #[must_use]
    pub fn to_device(&self, point: Point<i32>, bits: Bits) -> Point<i32> {
        let pixel = |fixed: i32| fixed.wrapping_add(8).div_euclid(16);
        if let Some((across, down)) = self.slide() {
            return Point { x: point.x.wrapping_add(pixel(across)), y: point.y.wrapping_add(pixel(down)) };
        }
        let (x, y) = self.sixteenths(point, bits);
        Point { x: pixel(x), y: pixel(y) }
    }

    /// 論理の点の、28.4 の装置の点。
    ///
    /// # 契約
    /// - 後: 単精度の行列を掛けた点と原点の分を、それぞれ 28.4 に丸めて 32 ビットで足す @test(points_follow_the_measured_rounding) @test(sake::guests mapbig::the_default_host_matches_windows)
    #[must_use]
    pub fn to_fixed(&self, point: Point<i32>, bits: Bits) -> (i64, i64) {
        let (x, y) = self.sixteenths(point, bits);
        (i64::from(x), i64::from(y))
    }

    /// [`Mapping::to_fixed`] の点。
    fn sixteenths(&self, point: Point<i32>, bits: Bits) -> (i32, i32) {
        if let Some((across, down)) = self.slide() {
            return (point.x.wrapping_mul(16).wrapping_add(across), point.y.wrapping_mul(16).wrapping_add(down));
        }
        let Some([a, b, c, d, x, y]) = self.device_matrix() else {
            return (0, 0);
        };
        let (across, down) = (single(point.x), single(point.y));
        let truncated = self.truncates(bits);
        let axis = |first: f32, second: f32, offset: f32| {
            let scaled = across * (first * 16.0) + down * (second * 16.0);
            fixed(if truncated { scaled.trunc() } else { scaled }).wrapping_add(fixed(offset * 16.0))
        };
        (axis(a, c, x), axis(b, d, y))
    }

    /// 装置の点の論理の点 (DPtoLP)。写像が戻せなければ `None`。
    ///
    /// # 契約
    /// - 後: 28.4 で折り返した点に単精度の逆行列を掛け、点の分と原点の分をそれぞれ中央を 0 から遠い側へ丸めて足す (GDI.MAP.DPROUND・
    ///   GDI.XFORM.WORLDINV) @test(points_follow_the_measured_rounding)
    /// - 後: 伸縮も回転もなければ、28.4 のずれを画素へ切り下げて引く @test(sake::guests mapmove::the_default_host_matches_windows)
    #[must_use]
    pub fn to_logical(&self, point: Point<i32>) -> Option<Point<i32>> {
        if let Some((across, down)) = self.slide() {
            return Some(Point { x: point.x.wrapping_sub(across.div_euclid(16)), y: point.y.wrapping_sub(down.div_euclid(16)) });
        }
        let (px, py) = (single(point.x.wrapping_mul(16)), single(point.y.wrapping_mul(16)));
        if self.worldly() {
            return self.through_matrix((px, py));
        }
        let extent = self.for_points();
        if extent.0 == 0 || extent.1 == 0 || self.window_ext.0 == 0 || self.window_ext.1 == 0 {
            return None;
        }
        let across = single(extent.0) / single(self.window_ext.0);
        let down = single(extent.1) / single(self.window_ext.1);
        let determinant = across * down;
        let axis = |value: f32, inverse: f32, window: i32, viewport: i32| {
            let scaled = fixed(value * (inverse / 16.0));
            // MM_ISOTROPIC は原点の分を倍精度で求める (GDI.MAP.ISOPOINTS)。
            let offset = if self.mode == Mode::Isotropic {
                whole((f64::from(window) - f64::from(viewport) * f64::from(inverse)).round())
            } else {
                fixed(single(window) - single(viewport) * inverse)
            };
            scaled.wrapping_add(offset)
        };
        Some(Point {
            x: axis(px, down / determinant, self.window_org.0, self.viewport_org.0),
            y: axis(py, across / determinant, self.window_org.1, self.viewport_org.1),
        })
    }

    /// 28.4 の装置の点の論理の点 (GetPath)。写像が戻せなければ `None`。
    ///
    /// # 契約
    /// - 後: 写像の種類によらず、世界の変換と伸幅と原点を合わせた単精度の行列の逆行列で戻す @test(sixteenths_return_through_the_map) @test(sake::guests widenpath::the_default_host_matches_windows)
    /// - 後: 伸縮も回転もなければ、最も近い画素の [`Mapping::to_logical`] @test(sake::guests mapmove::the_default_host_matches_windows)
    #[must_use]
    pub fn fixed_to_logical(&self, point: super::figure::Sixteenths) -> Option<Point<i32>> {
        if self.slide().is_some() {
            let Point { x, y } = super::path::nearest(point);
            return self.to_logical(Point { x: i32::clamped(x), y: i32::clamped(y) });
        }
        self.through_matrix((single(point.0.x), single(point.0.y)))
    }

    /// 28.4 の装置の点を、合わせた単精度の行列の逆行列で論理の点へ戻す。
    fn through_matrix(&self, (px, py): (f32, f32)) -> Option<Point<i32>> {
        let [a, b, c, d, x, y] = self.device_matrix()?;
        let determinant = a * d - b * c;
        if determinant == 0.0 {
            return None;
        }
        let [e, f, g, h] = [d / determinant, -b / determinant, -c / determinant, a / determinant];
        let (left, top) = (-(x * e + y * g), -(x * f + y * h));
        let axis = |first: f32, second: f32, offset: f32| fixed(px * (first / 16.0) + py * (second / 16.0)).wrapping_add(fixed(offset));
        Some(Point { x: axis(e, g, left), y: axis(f, h, top) })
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

    /// 世界の変換を置く。GM_ADVANCED でないか、行列式が 0 なら何も変えず偽 (GDI.XFORM.SINGULAR)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_world_needs_the_advanced_mode)
    pub fn set_world(&mut self, world: Matrix) -> bool {
        self.warm = false;
        let allowed = self.graphics == Graphics::Advanced && world[0] * world[3] - world[1] * world[2] != 0.0;
        if allowed {
            self.worn |= world.map(f32::to_bits) != self.world.map(f32::to_bits);
            self.world = world;
        }
        allowed
    }

    /// 世界の変換に掛けるか、単位に戻す。GM_ADVANCED でなければ何も変えず偽。掛け合わせた後の 32 ビットの GDI は次の点を
    /// 切り捨てる (GDI.XFORM.WARMX86)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_world_needs_the_advanced_mode)
    pub fn modify_world(&mut self, matrix: Matrix, how: Modify) -> bool {
        self.warm = false;
        if self.graphics != Graphics::Advanced {
            return false;
        }
        self.world = match how {
            Modify::Reset => IDENTITY,
            Modify::Before => combine(matrix, self.world),
            Modify::After => combine(self.world, matrix),
        };
        self.warm = how != Modify::Reset;
        self.worn |= how != Modify::Reset;
        true
    }
}

#[cfg(test)]
mod tests;
