//! glu32 の立体 (球・円柱・円盤) が opengl32 に出す呼び出しの列。
//!
//! Windows の glu32 が出す呼び出しを引数のビットまで測った並び (guest/gluquadric.golden) と同じ。

use crate::number::narrow;

/// 三角関数の値を覚える表の大きさより一つ小さい数。球の分割と、円柱と円盤の周の分割はここで打ち切る。
const MOST: i32 = 239;

/// gluQuadricDrawStyle の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawStyle {
    /// GLU_POINT。
    Point,
    /// GLU_LINE。
    Line,
    /// GLU_FILL。
    Fill,
    /// GLU_SILHOUETTE。
    Silhouette,
}

/// gluQuadricNormals の法線の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normals {
    /// GLU_SMOOTH。
    Smooth,
    /// GLU_FLAT。
    Flat,
    /// GLU_NONE。
    None,
}

/// gluQuadricOrientation の法線の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// GLU_OUTSIDE。
    Outside,
    /// GLU_INSIDE。
    Inside,
}

impl DrawStyle {
    /// GL の番号の描き方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`DrawStyle::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_010 => Some(DrawStyle::Point),
            100_011 => Some(DrawStyle::Line),
            100_012 => Some(DrawStyle::Fill),
            100_013 => Some(DrawStyle::Silhouette),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100010 から 100013 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            DrawStyle::Point => 100_010,
            DrawStyle::Line => 100_011,
            DrawStyle::Fill => 100_012,
            DrawStyle::Silhouette => 100_013,
        }
    }
}

impl Normals {
    /// GL の番号の作り方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`Normals::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_000 => Some(Normals::Smooth),
            100_001 => Some(Normals::Flat),
            100_002 => Some(Normals::None),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100000 から 100002 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Normals::Smooth => 100_000,
            Normals::Flat => 100_001,
            Normals::None => 100_002,
        }
    }
}

impl Orientation {
    /// GL の番号の向き。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`Orientation::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_020 => Some(Orientation::Outside),
            100_021 => Some(Orientation::Inside),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100020 か 100021 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Orientation::Outside => 100_020,
            Orientation::Inside => 100_021,
        }
    }
}

/// 立体の描き方の設定 (GLUquadric)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quadric {
    /// 法線の作り方。
    pub normals: Normals,
    /// テクスチャの座標を出すか。
    pub textured: bool,
    /// 法線の向き。
    pub orientation: Orientation,
    /// 描き方。
    pub style: DrawStyle,
}

impl Quadric {
    /// gluNewQuadric の設定。
    pub const NEW: Quadric = Quadric { normals: Normals::Smooth, textured: false, orientation: Orientation::Outside, style: DrawStyle::Fill };
}

/// glBegin の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    /// GL_POINTS。
    Points,
    /// GL_LINE_STRIP。
    Strip,
    /// GL_TRIANGLE_FAN。
    Fan,
    /// GL_QUAD_STRIP。
    Quads,
}

impl Outline {
    /// GL の番号。
    ///
    /// # 契約
    /// - 後: glBegin の引数 @test(windows_issues_the_same_calls)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Outline::Points => 0,
            Outline::Strip => 3,
            Outline::Fan => 6,
            Outline::Quads => 8,
        }
    }
}

/// opengl32 への一回の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    /// glBegin。
    Begin(Outline),
    /// glEnd。
    End,
    /// glNormal3f。
    Normal([f32; 3]),
    /// glTexCoord2f。
    TexCoord([f32; 2]),
    /// glVertex3f。
    Vertex([f32; 3]),
}

/// 呼び出しを順に受け取る所。
pub trait Sink {
    /// 途中で止める理由。
    type Stop;

    /// 呼び出しを一つ受け取る。
    ///
    /// # 契約
    /// - 拒む: 続けられなければ `Stop`
    ///
    /// # Errors
    /// 受け取る側が続けられないとき。
    fn put(&mut self, stroke: Stroke) -> Result<(), Self::Stop>;
}

/// gluSphere の引数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    /// 半径。
    pub radius: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 軸の向きの分割の数。
    pub stacks: i32,
}

/// gluCylinder の引数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    /// z が 0 の端の半径。
    pub base: f64,
    /// z が高さの端の半径。
    pub top: f64,
    /// 高さ。
    pub height: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 軸の向きの分割の数。
    pub stacks: i32,
}

/// gluPartialDisk の引数。gluDisk は 0 度から 360 度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    /// 内側の半径。
    pub inner: f64,
    /// 外側の半径。
    pub outer: f64,
    /// 周の分割の数。
    pub slices: i32,
    /// 半径の向きの分割の数。
    pub loops: i32,
    /// 初めの角 (度、y 軸から x 軸へ)。
    pub start: f64,
    /// 回る角 (度)。
    pub sweep: f64,
}

/// 描く立体。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// 球。
    Sphere(Sphere),
    /// 円柱と円錐。
    Cylinder(Cylinder),
    /// 円盤とその一部。
    Disk(Disk),
}

/// 描けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 引数の値が範囲の外 (GLU_INVALID_VALUE)。何も出さない。
    InvalidValue,
    /// 球と円柱の、法線が面ごとの塗り以外の描き方。Windows の glu32 は値を入れていないメモリを法線にする。
    UnsetNormals,
}

/// 角の正弦と余弦。
#[derive(Clone, Copy)]
struct Turn {
    /// 正弦。
    sine: f32,
    /// 余弦。
    cosine: f32,
}

impl Turn {
    /// 単精度の角 `angle` の正弦と余弦を倍精度で求めて、`scale` を掛けて丸める。
    ///
    /// # 契約
    /// - 後: Windows の glu32 の表の値 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn scaled(angle: f32, scale: f64) -> Turn {
        Turn { sine: narrow(scale * libm::sin(f64::from(angle))), cosine: narrow(scale * libm::cos(f64::from(angle))) }
    }

    /// 単精度の角の正弦と余弦 (単精度に丸める)。
    ///
    /// # 契約
    /// - 後: 倍率 1 の [`Turn::scaled`] @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn of(angle: f32) -> Turn {
        Turn::scaled(angle, 1.0)
    }
}

/// 周を `count` に分けた所 `at` の角 (`shift` は分割の幅で数えたずれ)。
///
/// # 契約
/// - 後: 2π (at - shift) / count を単精度に丸めた値 @test(windows_issues_the_same_calls)
///
/// 篩型で絞らない: どの値でも
fn around([at, count]: [i32; 2], shift: f64) -> f32 {
    narrow(2.0 * core::f64::consts::PI * (f64::from(at) - shift) / f64::from(count))
}

/// 整数の比を単精度にする。
///
/// # 契約
/// - 後: at / of @test(windows_issues_the_same_calls)
///
/// 篩型で絞らない: どの値でも
fn ratio([at, of]: [i32; 2]) -> f32 {
    narrow(f64::from(at) / f64::from(of))
}

/// 呼び出しを出す所。
struct Pen<'a, S: Sink> {
    /// 設定。
    quadric: Quadric,
    /// 受け取る側。
    sink: &'a mut S,
}

impl<S: Sink> Pen<'_, S> {
    /// glBegin。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn begin(&mut self, outline: Outline) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Begin(outline))
    }

    /// glEnd。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn end(&mut self) -> Result<(), S::Stop> {
        self.sink.put(Stroke::End)
    }

    /// glVertex3f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn vertex(&mut self, at: [f32; 3]) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Vertex(at))
    }

    /// テクスチャの座標を出す設定なら glTexCoord2f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn texture(&mut self, at: [f32; 2]) -> Result<(), S::Stop> {
        if self.quadric.textured { self.sink.put(Stroke::TexCoord(at)) } else { Ok(()) }
    }

    /// glNormal3f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn normal(&mut self, to: [f32; 3]) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Normal(to))
    }
}

/// 法線の向きの符号。
///
/// # 契約
/// - 後: 外向きなら 1、内向きなら -1 @test(windows_issues_the_same_calls)
///
/// 篩型で絞らない: どちらの向きも
const fn sign(orientation: Orientation) -> f32 {
    match orientation {
        Orientation::Outside => 1.0,
        Orientation::Inside => -1.0,
    }
}

/// 周の分割の表。`at` は 0 から分割の数までで、最後は最初と同じ。
struct Ring {
    /// 分割の数。
    slices: i32,
}

impl Ring {
    /// 所 `at` の頂点の向き。
    ///
    /// # 契約
    /// - 後: 角 2π at / slices の正弦と余弦 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn corner(&self, at: i32) -> Turn {
        Turn::of(around([if at == self.slices { 0 } else { at }, self.slices], 0.0))
    }

    /// 所 `at` の手前の面の中ほどの向き。
    ///
    /// # 契約
    /// - 後: 角 2π (at - 1/2) / slices の正弦と余弦 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn face(&self, at: i32) -> Turn {
        Turn::of(around([if at == self.slices { 0 } else { at }, self.slices], 0.5))
    }
}

/// 出力の順の所。`outward` なら 0 から `last` まで、そうでなければ逆。
///
/// # 契約
/// - 後: 0 以上 last 以下 @test(windows_issues_the_same_calls)
///
/// 篩型で絞らない: どの値でも
const fn ordered([at, last]: [i32; 2], forward: bool) -> i32 {
    if forward { at } else { last.saturating_sub(at) }
}

/// 球の分割。
#[derive(Clone, Copy)]
struct Globe {
    /// 半径。
    radius: f64,
    /// 周の分割の数。
    slices: i32,
    /// 軸の向きの分割の数。
    stacks: i32,
}

impl Globe {
    /// 緯度の所 `at` (`shift` は分割の幅で数えたずれ) の角の正弦と余弦。
    ///
    /// # 契約
    /// - 後: 角 π (at - shift) / stacks の正弦と余弦 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn latitude(self, at: i32, shift: f64) -> Turn {
        Turn::of(self.angle(at, shift))
    }

    /// 緯度の所 `at` の角。
    ///
    /// # 契約
    /// - 後: π (at - shift) / stacks を単精度に丸めた値 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn angle(self, at: i32, shift: f64) -> f32 {
        narrow(core::f64::consts::PI * (f64::from(at) - shift) / f64::from(self.stacks))
    }

    /// 頂点。両端の輪の半径は 0。
    ///
    /// # 契約
    /// - 後: 経度 `slice`・緯度 `stack` の点 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn point(self, [slice, stack]: [i32; 2]) -> [f32; 3] {
        let across = Ring { slices: self.slices }.corner(slice);
        // 半径を掛けるのは、法線の表と違って単精度に丸める前の正弦と余弦。
        let up = Turn::scaled(self.angle(stack, 0.0), self.radius);
        let wide = if stack == 0 || stack == self.stacks { 0.0 } else { up.sine };
        let high = up.cosine;
        [wide * across.sine, wide * across.cosine, high]
    }

    /// テクスチャの座標。
    ///
    /// # 契約
    /// - 後: 周と軸の向きの割合を 1 から引いた値 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn coords(self, [slice, stack]: [i32; 2]) -> [f32; 2] {
        [1.0 - ratio([slice, self.slices]), 1.0 - ratio([stack, self.stacks])]
    }

    /// 経度と緯度の向きから法線を作る。
    ///
    /// # 契約
    /// - 後: 向きの符号を掛けた単位の法線 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn direction(across: Turn, up: Turn, sign: f32) -> [f32; 3] {
        let (sine, cosine) = (sign * up.sine, sign * up.cosine);
        [across.sine * sine, across.cosine * sine, cosine]
    }

    /// 頂点の法線。
    ///
    /// # 契約
    /// - 後: 頂点の向き @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn smooth(self, [slice, stack]: [i32; 2], sign: f32) -> [f32; 3] {
        Globe::direction(Ring { slices: self.slices }.corner(slice), self.latitude(stack, 0.0), sign)
    }

    /// 面の法線。
    ///
    /// # 契約
    /// - 後: 面の中ほどの向き @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn flat(self, [slice, stack]: [i32; 2], sign: f32) -> [f32; 3] {
        Globe::direction(Ring { slices: self.slices }.face(slice), self.latitude(stack, 0.5), sign)
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 球の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn globe_point(&mut self, globe: Globe, at: [i32; 2]) -> Result<(), S::Stop> {
        self.texture(globe.coords(at))?;
        self.vertex(globe.point(at))
    }

    /// 塗った球の、テクスチャの無いときの北か南の扇。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn cap(&mut self, globe: Globe, south: bool) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, .. } = self.quadric;
        let sign = sign(orientation);
        let (pole, rim, face) = if south { (globe.stacks, globe.stacks.saturating_sub(1), globe.stacks) } else { (0, 1, 1) };
        if normals == Normals::Smooth {
            // 南の極の法線は、Windows の glu32 も軸の向きの分割の数の所の経度の値を使う。
            let slice = if south { globe.stacks } else { 0 };
            let across = if slice < globe.slices { Ring { slices: globe.slices }.corner(slice) } else { Ring { slices: globe.slices }.corner(0) };
            self.normal(Globe::direction(across, globe.latitude(pole, 0.0), sign))?;
        }
        self.begin(Outline::Fan)?;
        let height = narrow(globe.radius);
        self.vertex([0.0, 0.0, if south { -height } else { height }])?;
        let outside = orientation == Orientation::Outside;
        for step in 0..=globe.slices {
            let slice = ordered([step, globe.slices], outside == south);
            match normals {
                Normals::Smooth => self.normal(globe.smooth([slice, rim], sign))?,
                Normals::Flat => {
                    if outside == south {
                        self.normal(globe.flat([slice, face], sign))?;
                    } else if slice != globe.slices {
                        self.normal(globe.flat([slice.saturating_add(1), face], sign))?;
                    }
                }
                Normals::None => {}
            }
            self.vertex(globe.point([slice, rim]))?;
        }
        self.end()
    }

    /// 塗った球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn solid_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, textured, .. } = self.quadric;
        let sign = sign(orientation);
        let (first, after) = if textured {
            (0, globe.stacks)
        } else {
            self.cap(globe, false)?;
            self.cap(globe, true)?;
            (1, globe.stacks.saturating_sub(1))
        };
        for stack in first..after {
            self.begin(Outline::Quads)?;
            let (one, two) = match orientation {
                Orientation::Outside => (stack.saturating_add(1), stack),
                Orientation::Inside => (stack, stack.saturating_add(1)),
            };
            for slice in 0..=globe.slices {
                if normals == Normals::Smooth {
                    self.normal(globe.smooth([slice, one], sign))?;
                }
                self.globe_point(globe, [slice, one])?;
                match normals {
                    Normals::Smooth => self.normal(globe.smooth([slice, two], sign))?,
                    Normals::Flat => self.normal(globe.flat([slice, stack.saturating_add(1)], sign))?,
                    Normals::None => {}
                }
                self.globe_point(globe, [slice, two])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 線と輪郭の球: 緯線の後に経線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn wire_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let sign = sign(self.quadric.orientation);
        let smooth = self.quadric.normals == Normals::Smooth;
        for stack in 1..globe.stacks {
            self.begin(Outline::Strip)?;
            for slice in 0..=globe.slices {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
            self.end()?;
        }
        for slice in 0..globe.slices {
            self.begin(Outline::Strip)?;
            for stack in 0..=globe.stacks {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 点の球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn dotted_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let sign = sign(self.quadric.orientation);
        let smooth = self.quadric.normals == Normals::Smooth;
        self.begin(Outline::Points)?;
        for stack in 0..=globe.stacks {
            for slice in 0..globe.slices {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
        }
        self.end()
    }

    /// 球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn sphere(&mut self, sphere: Sphere) -> Result<(), S::Stop> {
        let globe = Globe { radius: sphere.radius, slices: sphere.slices.min(MOST), stacks: sphere.stacks.min(MOST) };
        match self.quadric.style {
            DrawStyle::Fill => self.solid_globe(globe),
            DrawStyle::Point => self.dotted_globe(globe),
            DrawStyle::Line | DrawStyle::Silhouette => self.wire_globe(globe),
        }
    }
}

/// 円柱の分割。
#[derive(Clone, Copy)]
struct Tube {
    /// 引数 (周の分割の数は打ち切った後)。
    cylinder: Cylinder,
    /// 法線の xy の長さ (向きの符号つき)。
    lean: f64,
    /// 法線の z (向きの符号なし)。
    rise: f32,
}

impl Tube {
    /// 軸の向きの所 `stack` の高さと半径。
    ///
    /// # 契約
    /// - 後: 両端の間を等しく分けた値 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn level(self, stack: i32) -> [f32; 2] {
        let Cylinder { base, top, height, stacks, .. } = self.cylinder;
        let shrink = narrow(base - top);
        let high = narrow(f64::from(stack) * height / f64::from(stacks));
        let wide = narrow(base - f64::from(shrink) * f64::from(ratio([stack, stacks])));
        [high, wide]
    }

    /// 所 `slice`・`stack` の頂点。
    ///
    /// # 契約
    /// - 後: 高さと半径の輪の上の点 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn point(self, [slice, stack]: [i32; 2]) -> [f32; 3] {
        let across = Ring { slices: self.cylinder.slices }.corner(slice);
        let [high, wide] = self.level(stack);
        [wide * across.sine, wide * across.cosine, high]
    }

    /// テクスチャの座標。
    ///
    /// # 契約
    /// - 後: 周は 1 から引き、軸の向きはそのままの割合 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn coords(self, [slice, stack]: [i32; 2]) -> [f32; 2] {
        [1.0 - ratio([slice, self.cylinder.slices]), ratio([stack, self.cylinder.stacks])]
    }

    /// 側面の法線。`shift` は分割の幅で数えたずれ、`up` は z (内向きでも Windows の glu32 は z の向きを変えない)。
    ///
    /// # 契約
    /// - 後: 傾きの長さを掛けた周の向きと `up` @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn normal(self, slice: i32, shift: f64, up: f32) -> [f32; 3] {
        let slices = self.cylinder.slices;
        let across = Turn::scaled(around([if slice == slices { 0 } else { slice }, slices], shift), self.lean);
        [across.sine, across.cosine, up]
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 円柱の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn tube_point(&mut self, tube: Tube, at: [i32; 2]) -> Result<(), S::Stop> {
        self.texture(tube.coords(at))?;
        self.vertex(tube.point(at))
    }

    /// 頂点ごとの法線の作り方に合わせた側面の法線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn side_normal(&mut self, tube: Tube, slice: i32) -> Result<(), S::Stop> {
        match self.quadric.normals {
            Normals::Smooth => self.normal(tube.normal(slice, 0.0, tube.rise)),
            Normals::Flat => self.normal(tube.normal(slice, 0.5, tube.rise)),
            Normals::None => Ok(()),
        }
    }

    /// 塗った円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn solid_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        let outside = self.quadric.orientation == Orientation::Outside;
        for stack in 0..tube.cylinder.stacks {
            self.begin(Outline::Quads)?;
            let next = stack.saturating_add(1);
            let one = if outside { stack } else { next };
            let two = if outside { next } else { stack };
            for slice in 0..=tube.cylinder.slices {
                self.side_normal(tube, slice)?;
                self.tube_point(tube, [slice, one])?;
                self.tube_point(tube, [slice, two])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 点の円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn dotted_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        self.begin(Outline::Points)?;
        for slice in 0..tube.cylinder.slices {
            if self.quadric.normals != Normals::None {
                self.normal(tube.normal(slice, 0.0, tube.rise))?;
            }
            for stack in 0..=tube.cylinder.stacks {
                self.tube_point(tube, [slice, stack])?;
            }
        }
        self.end()
    }

    /// 線と輪郭の円柱: 輪の後に軸の向きの線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn wire_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        let Cylinder { slices, stacks, .. } = tube.cylinder;
        if self.quadric.style == DrawStyle::Line {
            for stack in 1..stacks {
                self.hoop(tube, stack)?;
            }
        }
        self.hoop(tube, 0)?;
        self.hoop(tube, stacks)?;
        for slice in 0..slices {
            if self.quadric.normals != Normals::None {
                self.normal(tube.normal(slice, 0.0, 0.0))?;
            }
            self.begin(Outline::Strip)?;
            for stack in 0..=stacks {
                self.tube_point(tube, [slice, stack])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn cylinder(&mut self, tube: Tube) -> Result<(), S::Stop> {
        match self.quadric.style {
            DrawStyle::Fill => self.solid_tube(tube),
            DrawStyle::Point => self.dotted_tube(tube),
            DrawStyle::Line | DrawStyle::Silhouette => self.wire_tube(tube),
        }
    }

    /// 円柱の一つの輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn hoop(&mut self, tube: Tube, stack: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        for slice in 0..=tube.cylinder.slices {
            self.side_normal(tube, slice)?;
            self.tube_point(tube, [slice, stack])?;
        }
        self.end()
    }
}

/// 円盤の分割。角は整えた後。
#[derive(Clone, Copy)]
struct Plate {
    /// 引数 (周の分割の数は打ち切った後、角は 0 以上 360 以下の回る角)。
    disk: Disk,
}

impl Plate {
    /// 角を整える: -360 より小さい回る角と 360 より大きい回る角は一周。負の回る角は初めの角をずらして正にする。
    ///
    /// # 契約
    /// - 後: 回る角は 0 以上 360 以下 @test(sweeps_are_folded)
    ///
    /// 篩型で絞らない: どの値でも
    fn new(mut disk: Disk) -> Plate {
        if disk.sweep < -360.0 || disk.sweep > 360.0 {
            disk.sweep = 360.0;
        }
        if disk.sweep < 0.0 {
            disk.start += disk.sweep;
            disk.sweep = -disk.sweep;
        }
        disk.slices = disk.slices.min(MOST);
        Plate { disk }
    }

    /// 一周か。
    ///
    /// # 契約
    /// - 後: 回る角が 360 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn closed(self) -> bool {
        self.disk.sweep == 360.0
    }

    /// 向きの数。一周でなければ、終わりの角の所も別の向き。
    ///
    /// # 契約
    /// - 後: 分割の数か、その次の数 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn directions(self) -> i32 {
        if self.closed() { self.disk.slices } else { self.disk.slices.saturating_add(1) }
    }

    /// 所 `at` の向き。一周なら最後は最初と同じ。
    ///
    /// # 契約
    /// - 後: 初めの角から回る角を等しく分けた角の正弦と余弦 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn corner(self, at: i32) -> Turn {
        let Disk { slices, start, sweep, .. } = self.disk;
        let at = if self.closed() && at == slices { 0 } else { at };
        let first = narrow(start / 180.0 * core::f64::consts::PI);
        Turn::of(narrow(f64::from(first) + core::f64::consts::PI * sweep / 180.0 * f64::from(at) / f64::from(slices)))
    }

    /// 内側から数えない、外側から `ring` 番目の輪の半径。
    ///
    /// # 契約
    /// - 後: 外側と内側の間を等しく分けた値 @test(windows_issues_the_same_calls)
    ///
    /// 篩型で絞らない: どの値でも
    fn radius(self, ring: i32) -> f32 {
        let Disk { inner, outer, loops, .. } = self.disk;
        let width = narrow(outer - inner);
        narrow(outer - f64::from(width) * f64::from(ratio([ring, loops])))
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 円盤の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn plate_point(&mut self, plate: Plate, radius: f32, slice: i32) -> Result<(), S::Stop> {
        let across = plate.corner(slice);
        let half = narrow(f64::from(radius) / plate.disk.outer / 2.0);
        self.texture([narrow(f64::from(half * across.sine) + 0.5), narrow(f64::from(half * across.cosine) + 0.5)])?;
        self.vertex([radius * across.sine, radius * across.cosine, 0.0])
    }

    /// 塗った円盤。内側の半径が 0 なら、中心の周りは扇。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn solid_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        let Disk { inner, slices, loops, .. } = plate.disk;
        let outside = self.quadric.orientation == Orientation::Outside;
        let strips = if inner == 0.0 {
            self.begin(Outline::Fan)?;
            self.texture([0.5, 0.5])?;
            self.vertex([0.0; 3])?;
            let radius = plate.radius(loops.saturating_sub(1));
            for step in 0..=slices {
                self.plate_point(plate, radius, ordered([step, slices], !outside))?;
            }
            self.end()?;
            loops.saturating_sub(1)
        } else {
            loops
        };
        for ring in 0..strips {
            self.begin(Outline::Quads)?;
            let (one, two) = if outside { (ring, ring.saturating_add(1)) } else { (ring.saturating_add(1), ring) };
            let (one, two) = (plate.radius(one), plate.radius(two));
            for slice in 0..=slices {
                self.plate_point(plate, one, slice)?;
                self.plate_point(plate, two, slice)?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 円盤の輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn rim(&mut self, plate: Plate, ring: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        let radius = plate.radius(ring);
        for slice in 0..=plate.disk.slices {
            self.plate_point(plate, radius, slice)?;
        }
        self.end()
    }

    /// 円盤の半径の向きの線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn spoke(&mut self, plate: Plate, slice: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        for ring in 0..=plate.disk.loops {
            self.plate_point(plate, plate.radius(ring), slice)?;
        }
        self.end()
    }

    /// 点の円盤。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn dotted_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        self.begin(Outline::Points)?;
        for slice in 0..plate.directions() {
            for ring in 0..=plate.disk.loops {
                self.plate_point(plate, plate.radius(ring), slice)?;
            }
        }
        self.end()
    }

    /// 線の円盤。内側と外側の半径が同じなら一つの輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn wire_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        if plate.disk.inner == plate.disk.outer {
            return self.rim(plate, 0);
        }
        for ring in 0..=plate.disk.loops {
            self.rim(plate, ring)?;
        }
        for slice in 0..plate.directions() {
            self.spoke(plate, slice)?;
        }
        Ok(())
    }

    /// 輪郭の円盤。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn edged_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        if plate.disk.sweep < 360.0 {
            self.spoke(plate, 0)?;
            self.spoke(plate, plate.disk.slices)?;
        }
        self.rim(plate, 0)?;
        if plate.disk.inner == plate.disk.outer {
            return Ok(());
        }
        self.rim(plate, plate.disk.loops)
    }

    /// 円盤。法線は初めに一度だけ。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    fn disk(&mut self, plate: Plate) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, style, .. } = self.quadric;
        if normals != Normals::None {
            self.normal([0.0, 0.0, sign(orientation)])?;
        }
        match style {
            DrawStyle::Fill => self.solid_plate(plate),
            DrawStyle::Point => self.dotted_plate(plate),
            DrawStyle::Line => self.wire_plate(plate),
            DrawStyle::Silhouette => self.edged_plate(plate),
        }
    }
}

/// 立体を `sink` に出す。
///
/// # 契約
/// - 拒む: 範囲の外の引数と、値の無い法線になる描き方は [`Fault`] (何も出さない)。受け取る側が止めれば `Stop`
/// - 後: Windows の glu32 と同じ呼び出しの列 @test(windows_issues_the_same_calls)
///
/// # Errors
/// 受け取る側が止めたとき。
pub fn draw<S: Sink>(quadric: Quadric, shape: Shape, sink: &mut S) -> Result<Result<(), Fault>, S::Stop> {
    let flat_outline = quadric.normals == Normals::Flat && quadric.style != DrawStyle::Fill;
    let mut pen = Pen { quadric, sink };
    match shape {
        Shape::Sphere(sphere) => {
            if sphere.slices.min(MOST) < 2 || sphere.stacks < 1 || sphere.radius < 0.0 {
                return Ok(Err(Fault::InvalidValue));
            }
            if flat_outline {
                return Ok(Err(Fault::UnsetNormals));
            }
            pen.sphere(sphere)?;
        }
        Shape::Cylinder(mut cylinder) => {
            cylinder.slices = cylinder.slices.min(MOST);
            let Cylinder { base, top, height, slices, stacks } = cylinder;
            let shrink = narrow(base - top);
            let length = narrow(libm::sqrt(f64::from(shrink) * f64::from(shrink) + height * height));
            if slices < 2 || stacks < 1 || base < 0.0 || top < 0.0 || height < 0.0 || length == 0.0 {
                return Ok(Err(Fault::InvalidValue));
            }
            if flat_outline {
                return Ok(Err(Fault::UnsetNormals));
            }
            let lean = f64::from(sign(quadric.orientation)) * f64::from(narrow(height / f64::from(length)));
            pen.cylinder(Tube { cylinder, lean, rise: shrink / length })?;
        }
        Shape::Disk(disk) => {
            let Disk { inner, outer, slices, loops, .. } = disk;
            if slices.min(MOST) < 2 || loops < 1 || outer <= 0.0 || inner < 0.0 || inner > outer {
                return Ok(Err(Fault::InvalidValue));
            }
            pen.disk(Plate::new(disk))?;
        }
    }
    Ok(Ok(()))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
