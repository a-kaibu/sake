//! Direct3D 7 の頂点の灯り。頂点も光も、目を原点とする空間で扱う。
//!
//! 規則は Windows 実機の出力 (guest/d3d7light.golden・guest/d3d7shine.golden) で確かめる。

use sake_num::Clamped;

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

/// 目を原点とする空間へ写した光。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    reach: Reach,
    /// 光の進む向き。
    along: Vector,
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

impl Light {
    /// D3DLIGHT7 の 26 語を、視点の行列 `view` で目を原点とする空間へ写す。向きの無いスポットと方向光は `None`。
    ///
    /// # Errors
    ///
    /// 点光・スポット・方向光でなければ [`OtherKind`]。
    pub fn read(words: &[u32; 26], view: &Matrix) -> Result<Option<Self>, OtherKind> {
        let float = |at: usize| words.get(at).map_or(0.0, |word| f32::from_bits(*word));
        let three = |at: usize| [float(at), float(at.saturating_add(1)), float(at.saturating_add(2))];
        let rows = rows(view);
        let at = plus(through(three(13), &rows), shift(view));
        let along = unit(three(16)).and_then(|way| unit(through(way, &rows)));
        let kind = words.first().map_or(0, |word| *word);
        let from = |cone| Reach::From { at, range: float(19), fading: three(21), cone };
        let (reach, along) = match (kind, along) {
            (1, along) => (from(None), along.unwrap_or([0.0; 3])),
            (2, Some(along)) => (from(Some(Cone { inner: libm::cosf(float(24) / 2.0), outer: libm::cosf(float(25) / 2.0), falloff: float(20) })), along),
            (3, Some(along)) => (Reach::Everywhere, along),
            (2 | 3, None) => return Ok(None),
            _ => return Err(OtherKind),
        };
        Ok(Some(Self { reach, along, diffuse: three(1), specular: three(5), ambient: three(9) }))
    }

    /// 位置 `at` の頂点に届く向き (光から頂点へ) と強さ。
    fn arrival(&self, at: Vector) -> Option<(Vector, f32)> {
        let Reach::From { at: from, range, fading: [flat, linear, square], cone } = self.reach else {
            return Some((self.along, 1.0));
        };
        let way = minus(at, from);
        let distance = length(way);
        if distance >= range {
            return None;
        }
        let strength = 1.0 / (flat + linear * distance + square * distance * distance);
        if !strength.is_finite() || distance == 0.0 {
            return None;
        }
        let ray = divided(way, distance);
        let share = match cone {
            None => 1.0,
            // 円錐の角は半分にして効く。内と外の間は cos で補間し、falloff で曲げる (実機: d3d7light.golden の sl-b・sl-in)
            Some(cone) => cone.share(dot(ray, self.along))?,
        };
        Some((ray, share * strength))
    }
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
    camera: Camera,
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
        (plus(through(bare.at, &self.rows), self.shift), if self.evened { unit(normal).unwrap_or(normal) } else { normal })
    }
}

impl Rig {
    /// 光・材料・色の源・目の空間への行列から。`shiny`・`local`・`ambient` は欄を後で書き換える。
    #[must_use]
    pub const fn new(lights: Vec<Light>, material: Material, sources: Sources, camera: Camera) -> Self {
        Self { lights, material, sources, shiny: false, local: true, ambient: 0, camera }
    }

    /// 頂点の拡散の色と鏡面の色。
    #[must_use]
    pub fn shade(&self, bare: &Bare) -> [u32; 2] {
        let (at, normal) = self.camera.moved(bare);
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
        // 強さが 0 以下の材料は 1 として扱う。
        let power = self.shiny.then_some(if material.power > 0.0 { material.power } else { 1.0 });
        let mut diffuse = [0.0f32; 3];
        let mut specular = [0.0f32; 3];
        for light in &self.lights {
            let Some((ray, strength)) = light.arrival(at) else { continue };
            add(&mut diffuse, around, light.ambient, strength);
            let facing = dot(normal, ray.map(|part| -part));
            if facing <= 0.0 {
                continue;
            }
            if let Some(power) = power {
                add(&mut specular, gleam, light.specular, self.glint(at, normal, ray, power) * strength);
            }
            add(&mut diffuse, surface, light.diffuse, facing * strength);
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

    /// 鏡面の明るさ。
    fn glint(&self, at: Vector, normal: Vector, ray: Vector, power: f32) -> f32 {
        let toward = if self.local {
            unit(minus([0.0; 3], at)).and_then(|seen| unit(minus(seen, ray)))
        } else {
            unit(minus([0.0, 0.0, -1.0], ray))
        };
        let facing = toward.map_or(0.0, |way| dot(normal, way));
        if facing > 0.0 { curved(facing, power) } else { 0.0 }
    }
}

/// 内積 `facing` を `power` 乗した明るさ。表の近い二つの値を補間する (実機: guest/d3d7shine.golden)。
fn curved(facing: f32, power: f32) -> f32 {
    let place = facing * STEPS;
    let near = place.round();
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
    [at, at.saturating_add(1), at.saturating_add(2)].map(|index| m.get(index).map_or(0.0, |word| f32::from_bits(*word)))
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
    truncate((value.clamp(0.0, 1.0) * 255.0).round_ties_even()).map_or(0, u32::clamped)
}

/// 赤・緑・青のチャンネルを、アルファが 0 の一語に並べる。
const fn packed([red, green, blue]: [u32; 3]) -> u32 {
    red << 16 | green << 8 | blue
}
