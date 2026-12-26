//! Direct3D の頂点の灯り。Direct3D 7 は頂点も光も目を原点とする空間で扱い、Direct3D 5・6 は光を頂点の空間へ写す ([`Law`])。
//!
//! 規則は Windows 実機の出力 (guest/d3d7light.golden・guest/d3d7shine.golden・guest/d3d6shine.golden) で確かめる。

use sake_num::{Absent, Clamped, OrAbsent as _};

use super::float::truncate;

/// 三次元のベクトル。
type Vector = [f32; 3];

/// 鏡面の強さの表の刻み。
const STEPS: f32 = 255.0;

/// 灯す前の頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bare {
    /// 位置。
    pub at: [f32; 3],
    /// 法線。
    pub normal: [f32; 3],
    /// 拡散の色。
    pub color: u32,
    /// 鏡面の色。
    pub specular: u32,
}

/// 光の種類ごとの届き方。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// 点光。`cone` があればスポット。
    From { at: Vector, range: f32, fading: Vector, cone: Option<Cone> },
    /// 方向光。
    Everywhere,
}

/// スポットの円錐。中心の向きは [`Light::along`]。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cone {
    inner: f32,
    outer: f32,
    falloff: f32,
}

/// 装置の版と、光の記述の形による、灯り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
    /// Direct3D 7 の装置。目を原点とする空間で灯す。
    Seven,
    /// D3DLIGHT を使う Direct3D 5・6 の装置。
    First,
    /// D3DLIGHT2 を使う Direct3D 5・6 の装置。
    Second,
}

/// 鏡面の向きの決め方。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gloss {
    /// Direct3D 7: 装置の LOCALVIEWER で、頂点ごとの目への向きか手前の向きを選ぶ。
    ByState,
    /// 頂点ごとに、光への向きと、この位置の目への向きの真ん中 (D3DLIGHT2)。
    Viewer(Vector),
    /// どの頂点でも同じ向き (D3DLIGHT)。点光とスポットの明るさは、さらに距離で割る。
    Halfway(Vector),
}

/// 灯す空間へ写した光。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    law: Law,
    reach: Reach,
    /// 光の進む向き。
    along: Vector,
    /// 届き方を測る前に、頂点の位置に軸ごとに掛ける倍率。
    scale: Vector,
    gloss: Gloss,
    diffuse: Vector,
    specular: Vector,
    ambient: Vector,
}

/// D3DLIGHT7 の種類を灯せない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtherKind;

/// 4 行 4 列の行列 (行ベクトルに右から掛ける)。
pub type Matrix = [u32; 16];

/// 材料の色 (D3DMATERIAL7)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// 拡散の赤・緑・青・アルファ。
    pub diffuse: [f32; 4],
    /// 環境の色。
    pub ambient: [f32; 4],
    /// 鏡面の色。
    pub specular: [f32; 4],
    /// 放つ色。
    pub emissive: [f32; 4],
    /// 鏡面の強さ。
    pub power: f32,
}

impl Material {
    /// SetMaterial の 17 語から。
    #[must_use]
    pub fn read(words: &[u32; 17]) -> Self {
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, power] = words.map(f32::from_bits);
        Self { diffuse: [a, b, c, d], ambient: [e, f, g, h], specular: [i, j, k, l], emissive: [m, n, o, p], power }
    }
}

/// 材料の色の源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 材料の色。
    Material,
    /// 頂点の拡散の色。
    Diffuse,
    /// 頂点の鏡面の色。
    Specular,
}

/// 拡散・環境・鏡面・放つ色の源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    /// 拡散。
    pub diffuse: Source,
    /// 環境。
    pub ambient: Source,
    /// 鏡面。
    pub specular: Source,
    /// 放つ色。
    pub emissive: Source,
}

/// 光の記述の位置 `at` の数。
fn float(words: &[u32; 26], at: usize) -> f32 {
    words.get(at).map(|word| f32::from_bits(*word)).absent(Absent::PastEnd, 0.0)
}

/// 光の記述の位置 `at` からの三つの数。
fn triple(words: &[u32; 26], at: usize) -> Vector {
    [float(words, at), float(words, at.saturating_add(1)), float(words, at.saturating_add(2))]
}

/// 26 語の光の記述 `words` から、届き方と向き。`at` と `along` は灯す空間へ写したもの。点光・スポット・方向光・平行点光のほかは [`OtherKind`]。
/// 平行点光 (4) は Direct3D 5・6 だけが持つ。
fn reach_of(words: &[u32; 26], law: Law, at: Vector, along: Option<Vector>) -> Result<Option<(Reach, Vector)>, OtherKind> {
    let kind = words.first().copied().absent(Absent::Empty, 0);
    let falloff = match law {
        Law::Seven | Law::Second => float(words, 20),
        Law::First => 1.0,
    };
    let from = |cone| Reach::From { at, range: float(words, 19), fading: triple(words, 21), cone };
    Ok(match (kind, along) {
        (1, along) => Some((from(None), along.absent(Absent::Omitted, [0.0; 3]))),
        (2, Some(along)) => Some((from(Some(Cone { inner: libm::cosf(float(words, 24) / 2.0), outer: libm::cosf(float(words, 25) / 2.0), falloff })), along)),
        (3, Some(along)) => Some((Reach::Everywhere, along)),
        (2 | 3, None) => None,
        (4, _) if law != Law::Seven => unit(at.map(|part| -part)).map(|along| (Reach::Everywhere, along)),
        _ => return Err(OtherKind),
    })
}

/// 光の記述 (26 語) の色の三つを含めて、灯す空間の光にする。
fn lit(words: &[u32; 26], law: Law, (reach, along): (Reach, Vector), scale: Vector, gloss: Gloss) -> Light {
    Light { law, reach, along, scale, gloss, diffuse: triple(words, 1), specular: triple(words, 5), ambient: triple(words, 9) }
}

/// world と view の行列の、光を頂点の空間へ写すための部品。
struct Space {
    /// world の 3x3 の行と、その長さ。
    rows: [Vector; 3],
    lengths: Vector,
    /// world の平行移動。
    shift: Vector,
    /// world の空間での目の位置。
    eye: Vector,
}

impl Space {
    /// 目の位置は、view の平行移動を view の 3x3 の転置で戻して符号を変えたもの。
    fn new(world: &Matrix, view: &Matrix) -> Self {
        let world_rows = rows(world);
        let away = shift(view);
        Self { rows: world_rows, lengths: world_rows.map(length), shift: shift(world), eye: turned(away.map(|part| -part), &rows(view)) }
    }

    /// world の行を、長さの逆数 (`twice` なら二乗の逆数) 倍したもの。長さ 0 の行は 0。
    fn scaled(&self, twice: bool) -> [Vector; 3] {
        let [first, second, third] = self.rows;
        let [a, b, c] = self.lengths.map(|size| {
            if size == 0.0 {
                0.0
            } else if twice {
                1.0 / (size * size)
            } else {
                1.0 / size
            }
        });
        [first.map(|part| part * a), second.map(|part| part * b), third.map(|part| part * c)]
    }
}

impl Light {
    /// D3DLIGHT7 の 26 語を、視点の行列 `view` で目を原点とする空間へ写す。向きの無いスポットと方向光は `None`。
    ///
    /// # Errors
    ///
    /// 点光・スポット・方向光でなければ [`OtherKind`]。
    pub fn read(words: &[u32; 26], view: &Matrix) -> Result<Option<Self>, OtherKind> {
        let rows = rows(view);
        let at = plus(through(triple(words, 13), &rows), shift(view));
        let along = unit(triple(words, 16)).and_then(|way| unit(through(way, &rows)));
        Ok(reach_of(words, Law::Seven, at, along)?.map(|reach| lit(words, Law::Seven, reach, [1.0; 3], Gloss::ByState)))
    }

    /// Direct3D 5・6 の光の 26 語を、world と view の行列で頂点の空間へ写す。`second` は記述が D3DLIGHT2 か。向きの無いスポットと方向光は `None`。
    ///
    /// # Errors
    ///
    /// 点光・スポット・方向光・平行点光でなければ [`OtherKind`]。
    pub fn early(words: &[u32; 26], second: bool, world: &Matrix, view: &Matrix) -> Result<Option<Self>, OtherKind> {
        let space = Space::new(world, view);
        let law = if second { Law::Second } else { Law::First };
        let heading = unit(triple(words, 16));
        let moved = minus(triple(words, 13), space.shift);
        let (at, along, scale) = if second {
            let rows = space.scaled(false);
            (turned(moved, &rows), heading.and_then(|way| unit(turned(way, &rows))), space.lengths)
        } else {
            (turned(moved, &space.scaled(true)), heading.and_then(|way| unit(turned(way, &space.rows))), [1.0; 3])
        };
        let Some((reach, along)) = reach_of(words, law, at, along)? else { return Ok(None) };
        let gloss = if second {
            Gloss::Viewer(turned(minus(space.eye, space.shift), &space.scaled(false)))
        } else {
            let from = match reach {
                Reach::From { at, .. } => at,
                Reach::Everywhere => along.map(|part| -part),
            };
            let eye = turned(minus(space.eye, space.shift), &space.rows);
            let zero = [0.0; 3];
            Gloss::Halfway(unit(plus(unit(from).absent(Absent::DividedByZero, zero), unit(eye).absent(Absent::DividedByZero, zero))).absent(Absent::DividedByZero, zero))
        };
        Ok(Some(lit(words, law, (reach, along), scale, gloss)))
    }

    /// 位置 `at` の頂点に届く光。
    fn arrival(&self, at: Vector) -> Option<Arrival> {
        let Reach::From { at: from, range, fading: [flat, linear, square], cone } = self.reach else {
            return Some(Arrival { ray: self.along, strength: 1.0, distance: 1.0 });
        };
        let way = minus(times(at, self.scale), from);
        let distance = length(way);
        let quadratic = |at: f32| flat + linear * at + square * at * at;
        let strength = match self.law {
            Law::Seven | Law::Second if distance >= range => return None,
            Law::Seven => 1.0 / quadratic(distance),
            // D3DLIGHT には届く距離が無い。強さは 1 で止まる。
            Law::First => (1.0 / quadratic(distance)).min(1.0),
            Law::Second => quadratic((range - distance) / range),
        };
        if !strength.is_finite() || distance == 0.0 {
            return None;
        }
        let ray = divided(way, distance);
        let share = match cone {
            None => 1.0,
            // 円錐の角は半分にして効く。内と外の間は cos で補間し、falloff で曲げる (実機: d3d7light.golden の sl-b・sl-in)
            Some(cone) => cone.share(dot(ray, self.along))?,
        };
        Some(Arrival { ray, strength: share * strength, distance })
    }
}

/// 一つの光が頂点へ届く量。
#[derive(Clone, Copy)]
struct Arrival {
    /// 光から頂点への向き。
    ray: Vector,
    /// 弱まった強さ。
    strength: f32,
    distance: f32,
}

impl Cone {
    /// 中心の向きとの角の cos が `facing` の向きへ出る割合。
    fn share(&self, facing: f32) -> Option<f32> {
        if facing >= self.inner {
            Some(1.0)
        } else if facing <= self.outer {
            None
        } else {
            Some(libm::powf((facing - self.outer) / (self.inner - self.outer), self.falloff))
        }
    }
}

/// 描画一回の間は変わらない、灯す計算の材料。
#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    /// 灯っている光。
    pub lights: Vec<Light>,
    /// 材料。
    pub material: Material,
    /// 色の源。
    pub sources: Sources,
    /// 鏡面の色を求めるか (SPECULARENABLE)。
    pub shiny: bool,
    /// 鏡面の向きを頂点ごとの目への向きで求めるか (LOCALVIEWER)。
    pub local: bool,
    /// 環境光 (D3DCOLOR)。
    pub ambient: u32,
    /// 頂点を目を原点とする空間へ写す行列。無ければ頂点の空間のまま灯す (Direct3D 5・6)。
    camera: Option<Camera>,
}

/// 頂点を目を原点とする空間へ写す行列。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    rows: [Vector; 3],
    shift: Vector,
    /// 3x3 の逆行列の行。法線には、この転置を掛ける。
    normal: [Vector; 3],
    /// 写した法線の長さを 1 に揃えるか (NORMALIZENORMALS)。
    evened: bool,
}

impl Camera {
    /// world と view の積 `both` から。`evened` なら法線の長さを 1 に揃える。
    #[must_use]
    pub fn new(both: &Matrix, evened: bool) -> Self {
        let rows = rows(both);
        Self { rows, shift: shift(both), normal: inverse(&rows), evened }
    }

    fn moved(&self, bare: &Bare) -> (Vector, Vector) {
        let normal = turned(bare.normal, &self.normal);
        (plus(through(bare.at, &self.rows), self.shift), if self.evened { unit(normal).absent(Absent::DividedByZero, normal) } else { normal })
    }
}

impl Rig {
    /// 光・材料・色の源・目の空間への行列から。`shiny`・`local`・`ambient` は欄を後で書き換える。
    #[must_use]
    pub const fn new(lights: Vec<Light>, material: Material, sources: Sources, camera: Camera) -> Self {
        Self { lights, material, sources, shiny: false, local: true, ambient: 0, camera: Some(camera) }
    }

    /// Direct3D 5・6 の装置の灯り。頂点の空間のまま灯し、強さが 0 以下の材料は鏡面を持たない。
    #[must_use]
    pub const fn early(lights: Vec<Light>, material: Material, sources: Sources) -> Self {
        Self { lights, material, sources, shiny: false, local: true, ambient: 0, camera: None }
    }

    /// 頂点の拡散の色と鏡面の色。
    #[must_use]
    pub fn shade(&self, bare: &Bare) -> [u32; 2] {
        let (at, normal) = self.camera.as_ref().map(|camera| camera.moved(bare)).absent(Absent::Omitted, (bare.at, bare.normal));
        let material = &self.material;
        let pick = |source: Source, own: [f32; 4]| match source {
            Source::Material => [own[0], own[1], own[2]],
            Source::Diffuse => channels(bare.color),
            Source::Specular => channels(bare.specular),
        };
        let surface = pick(self.sources.diffuse, material.diffuse);
        let around = pick(self.sources.ambient, material.ambient);
        let gleam = pick(self.sources.specular, material.specular);
        let glow = pick(self.sources.emissive, material.emissive);
        // 強さが 0 以下の材料は、Direct3D 7 では 1 として扱い、Direct3D 5・6 では鏡面を持たない。
        let power = self.shiny.then_some(material.power).and_then(|power| if power > 0.0 { Some(power) } else { self.camera.map(|_| 1.0) });
        let mut diffuse = [0.0f32; 3];
        let mut specular = [0.0f32; 3];
        for light in &self.lights {
            let Some(arrival) = light.arrival(at) else { continue };
            add(&mut diffuse, around, light.ambient, arrival.strength);
            let facing = dot(normal, arrival.ray.map(|part| -part));
            if facing <= 0.0 {
                continue;
            }
            if let Some(power) = power {
                add(&mut specular, gleam, light.specular, self.glint(light, at, normal, &arrival, power));
            }
            add(&mut diffuse, surface, light.diffuse, facing * arrival.strength);
        }
        // 環境光は材料の環境の色を掛けて足し、放つ色はそのまま足す (実機: d3d7light.golden の emis-half)。
        add(&mut diffuse, channels(self.ambient), around, 1.0);
        add(&mut diffuse, glow, [1.0; 3], 1.0);
        let alpha = match self.sources.diffuse {
            Source::Material => nearest(material.diffuse[3]) << 24,
            Source::Diffuse => bare.color & 0xff00_0000,
            Source::Specular => bare.specular & 0xff00_0000,
        };
        [packed(diffuse.map(nearest)) | alpha, packed(specular.map(nearest)) | bare.specular & 0xff00_0000]
    }

    /// 鏡面の明るさに、光の強さを掛けたもの。向きが法線の裏なら 0。D3DLIGHT と D3DLIGHT2 では、法線との内積は 1 で止まる。
    fn glint(&self, light: &Light, at: Vector, normal: Vector, arrival: &Arrival, power: f32) -> f32 {
        let (toward, share) = match light.gloss {
            Gloss::Halfway(way) => (Some(way), arrival.strength / arrival.distance),
            Gloss::ByState if !self.local => (unit(minus([0.0, 0.0, -1.0], arrival.ray)), arrival.strength),
            Gloss::ByState => (unit(minus([0.0; 3], at)).and_then(|seen| unit(minus(seen, arrival.ray))), arrival.strength),
            Gloss::Viewer(eye) => (unit(minus(eye, times(at, light.scale))).and_then(|seen| unit(minus(seen, arrival.ray))), arrival.strength),
        };
        let facing = toward.map(|way| dot(normal, way)).absent(Absent::Omitted, 0.0);
        let facing = match light.law {
            Law::Seven => facing,
            Law::First | Law::Second => facing.min(1.0),
        };
        if facing > 0.0 { curved(light.law, facing, power) * share } else { 0.0 }
    }
}

/// 内積 `facing` を `power` 乗した明るさ。表の近い二つの値を補間する (実機: guest/d3d7shine.golden)。近い値は、Direct3D 7 では最も近い点、
/// ほかでは手前の点 (guest/d3d6glow.golden)。
fn curved(law: Law, facing: f32, power: f32) -> f32 {
    let place = facing * STEPS;
    let near = match law {
        Law::Seven => place.round(),
        Law::First | Law::Second => place.floor(),
    };
    if near >= STEPS {
        return 1.0;
    }
    let value = libm::powf(near / STEPS, power);
    value + (libm::powf((near + 1.0) / STEPS, power) - value) * (place - near)
}

fn rows(m: &Matrix) -> [Vector; 3] {
    [0, 4, 8].map(|at| three(m, at))
}

fn shift(m: &Matrix) -> Vector {
    three(m, 12)
}

fn three(m: &Matrix, at: usize) -> Vector {
    [at, at.saturating_add(1), at.saturating_add(2)].map(|index| m.get(index).map(|word| f32::from_bits(*word)).absent(Absent::PastEnd, 0.0))
}

const fn dot([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> f32 {
    ax * bx + ay * by + az * bz
}

const fn plus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax + bx, ay + by, az + bz]
}

const fn minus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax - bx, ay - by, az - bz]
}

const fn times([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax * bx, ay * by, az * bz]
}

fn length(v: Vector) -> f32 {
    libm::sqrtf(dot(v, v))
}

/// 三つの行それぞれとの内積。
fn turned(v: Vector, rows: &[Vector; 3]) -> Vector {
    rows.map(|row| dot(v, row))
}

/// 行ベクトルに、三つの行の行列を右から掛ける。
fn through([x, y, z]: Vector, [first, second, third]: &[Vector; 3]) -> Vector {
    plus(plus(first.map(|part| part * x), second.map(|part| part * y)), third.map(|part| part * z))
}

fn divided(v: Vector, size: f32) -> Vector {
    let share = 1.0 / size;
    v.map(|part| part * share)
}

fn unit(v: Vector) -> Option<Vector> {
    let size = length(v);
    if size == 0.0 { None } else { Some(divided(v, size)) }
}

/// 色 `one` と `other` の積に `share` を掛けて足す。
fn add(sum: &mut Vector, one: Vector, other: Vector, share: f32) {
    for (slot, part) in sum.iter_mut().zip(times(one, other)) {
        *slot += part * share;
    }
}

/// 色の赤・緑・青を 0 から 1 に。
fn channels(color: u32) -> Vector {
    let [blue, green, red, _] = color.to_le_bytes();
    [red, green, blue].map(|part| f32::from(part) / 255.0)
}

/// 3x3 の行列の逆行列。余因子で求め、各演算は単精度で丸める。
fn inverse([[a, b, c], [d, e, f], [g, h, i]]: &[Vector; 3]) -> [Vector; 3] {
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det == 0.0 || !det.is_finite() {
        return [[0.0; 3]; 3];
    }
    let share = 1.0 / det;
    [
        [(e * i - f * h) * share, (c * h - b * i) * share, (b * f - c * e) * share],
        [(f * g - d * i) * share, (a * i - c * g) * share, (c * d - a * f) * share],
        [(d * h - e * g) * share, (b * g - a * h) * share, (a * e - b * d) * share],
    ]
}

/// 0 から 1 の浮動小数点を、255 倍して最も近い 8 ビットのチャンネルに。真ん中なら偶数へ丸める。
fn nearest(value: f32) -> u32 {
    truncate((value.clamp(0.0, 1.0) * 255.0).round_ties_even()).map(u32::clamped).absent(Absent::OutOfRange, 0)
}

/// 赤・緑・青のチャンネルを、アルファが 0 の一語に並べる。
const fn packed([red, green, blue]: [u32; 3]) -> u32 {
    red << 16 | green << 8 | blue
}
