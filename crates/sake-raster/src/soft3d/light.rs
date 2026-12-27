//! Direct3D の頂点の灯り。Direct3D 7 は頂点も光も目を原点とする空間で扱い、Direct3D 5・6 は光を頂点の空間へ写す ([`Law`])。
//!
//! 規則は Windows 実機の出力 (guest/d3d7light.golden・guest/d3d7shine.golden・guest/d3d6shine.golden) で確かめる。

mod rig;

pub use self::rig::{Rig, Camera};
use self::rig::{Arrival, Cone, rows, shift};

mod vector;

use self::vector::{dot, plus, minus, times, length, turned, through, divided, unit, add, channels, inverse, nearest, packed};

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
