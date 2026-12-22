//! 頂点の光: 材質と光から、頂点の色と反射の色を作る。
//!
//! 節: D3D8.LIGHT (カメラの空間で、材質の放つ色と周りの光に、光ごとの拡散・反射を足し、0 から 1 で止める)、D3D8.LIGHT.SPOT (円錐の間は、
//! 角の余弦の割合を D3DLIGHT8 の Falloff 乗する)、D3D8.LIGHT.VIEW (LOCALVIEWER でなければ見る向きは奥から手前)。

use super::color::{Rgba, byte, color, share};
use super::texgen::{Matrix, Seen, through};

/// 光の形ごとの値。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// 平行な光。
    Along,
    /// 点の光。届く隔たりと、隔たりの 0・1・2 乗に掛ける薄れ方。
    Point([f32; 4]),
    /// 円錐の光。点の光の値と、内と外の円錐の半分の角の余弦と、間の冪。
    Spot([f32; 4], [f32; 3]),
}

/// カメラの空間の光。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Light {
    /// 拡散・反射・周りの色。
    colors: [Rgba; 3],
    /// 位置。
    place: [f32; 3],
    /// 進む向き。
    way: [f32; 3],
    /// 届き方。
    reach: Reach,
}

/// 材質の色を取る所 (D3DMATERIALCOLORSOURCE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Source {
    /// 材質。
    Material,
    /// 頂点の色。
    Diffuse,
    /// 頂点の反射の色。
    Specular,
}

/// 光の計算の状態。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win) struct Lighting {
    /// 点けた光。
    pub(in crate::win) lights: Vec<Light>,
    /// 材質の拡散・反射・周り・放つ色と、それぞれを取る所。
    pub(in crate::win) colors: [(Rgba, Source); 4],
    /// 材質の反射の冪。
    pub(in crate::win) power: f32,
    /// D3DRS_AMBIENT (D3DCOLOR)。
    pub(in crate::win) ambient: u32,
    /// 反射を求めるか (D3DRS_SPECULARENABLE)。
    pub(in crate::win) shines: bool,
}

/// 二つの向きの内積。
///
/// # 契約
/// - 後: 初めの成分から順に足した単精度の和 @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn([f32; _], [f32; _]) -> f32)]
fn dot([ax, ay, az]: [f32; 3], [bx, by, bz]: [f32; 3]) -> f32 {
    ax * bx + ay * by + az * bz
}

/// 長さを 1 にした向き。
///
/// # 契約
/// - 後: 長さ 0 なら 0 のまま @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn([f32; _]) -> [f32; _])]
fn unit(way: [f32; 3]) -> [f32; 3] {
    let length = dot(way, way).sqrt();
    if length == 0.0 { way } else { way.map(|value| value / length) }
}

/// 二つの色の、段ごとの `join`。
///
/// # 契約
/// - 後: 段ごとの答え @test(sake::guests d3d8light::the_default_host_matches_windows)
#[flux_rs::spec(fn([f32; _], [f32; _], F) -> [f32; _])]
fn each<F: Fn(f32, f32) -> f32>([ar, ag, ab, aa]: Rgba, [br, bg, bb, ba]: Rgba, join: F) -> Rgba {
    [join(ar, br), join(ag, bg), join(ab, bb), join(aa, ba)]
}

impl Source {
    /// 番号 `code` (D3DMATERIALCOLORSOURCE) の所。
    ///
    /// # 契約
    /// - 拒む: 0 から 2 でなければ `None`
    /// - 後: 番号の所 @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        match code {
            0 => Some(Source::Material),
            1 => Some(Source::Diffuse),
            2 => Some(Source::Specular),
            _ => None,
        }
    }
}

impl Light {
    /// D3DLIGHT8 の語 `words` の、カメラの行列 `view` で見た光。
    ///
    /// # 契約
    /// - 拒む: 種類が 1 から 3 でなければ `None`
    /// - 後: 位置と向きをカメラの空間へ移した光 @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (種類だけを拒む)
    #[flux_rs::spec(fn(&[u32; _], &[f32; _]) -> Option<Self>)]
    pub(in crate::win) fn of(words: &[u32; 26], view: &Matrix) -> Option<Self> {
        let [kind, values @ ..] = words;
        let [dr, dg, db, da, sr, sg, sb, sa, ar, ag, ab, aa, x, y, z, wx, wy, wz, range, falloff, still, linear, square, inner, outer] = values.map(f32::from_bits);
        let near = [range, still, linear, square];
        let half = |angle: f32| libm::cosf(angle / 2.0);
        let reach = match kind {
            1 => Reach::Point(near),
            2 => Reach::Spot(near, [half(inner), half(outer), falloff]),
            3 => Reach::Along,
            _ => return None,
        };
        let seen = |[x, y, z]: [f32; 3], w: f32| {
            let [x, y, z, _] = through([x, y, z, w], view);
            [x, y, z]
        };
        Some(Light { colors: [[dr, dg, db, da], [sr, sg, sb, sa], [ar, ag, ab, aa]], place: seen([x, y, z], 1.0), way: unit(seen([wx, wy, wz], 0.0)), reach })
    }

    /// カメラの空間の位置 `place` から見た、光への向きと強さ。
    ///
    /// # 契約
    /// - 拒む: 光の届かない所なら `None`
    /// - 後: 長さ 1 の向きと、隔たりと円錐の角で薄れた強さ @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> Option<([f32; _], f32)>)]
    fn toward(&self, [px, py, pz]: [f32; 3]) -> Option<([f32; 3], f32)> {
        let back = self.way.map(|value| -value);
        let ([range, still, linear, square], cone) = match self.reach {
            Reach::Along => return Some((back, 1.0)),
            Reach::Point(near) => (near, None),
            Reach::Spot(near, cone) => (near, Some(cone)),
        };
        let [x, y, z] = self.place;
        let way = [x - px, y - py, z - pz];
        let far = dot(way, way).sqrt();
        if far > range {
            return None;
        }
        let way = way.map(|value| value / far);
        let strength = 1.0 / (still + linear * far + square * far * far);
        let Some([inner, outer, falloff]) = cone else { return Some((way, strength)) };
        let angle = dot(way, back);
        if angle > inner {
            Some((way, strength))
        } else if angle <= outer {
            None
        } else {
            Some((way, strength * libm::powf((angle - outer) / (inner - outer), falloff)))
        }
    }
}

impl Lighting {
    /// カメラの空間の値 `seen` と、色と反射の色 `own` の頂点の、光を受けた色と反射の色。
    ///
    /// # 契約
    /// - 後: 0 から 1 で止めて 8 ビットへ丸めた色。アルファは材質の拡散と反射の色のアルファ。反射を求めなければ、頂点の反射の色のまま @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, &Seen, ([f32; _], [f32; _])) -> ([f32; _], [f32; _]))]
    pub(super) fn lit(&self, seen: &Seen, own: (Rgba, Rgba)) -> (Rgba, Rgba) {
        let [diffuse, specular, ambient, emissive] = self.colors.map(|(color, source)| match source {
            Source::Material => color,
            Source::Diffuse => own.0,
            Source::Specular => own.1,
        });
        let [x, y, z, _] = seen.place;
        let eye = if seen.local { unit([-x, -y, -z]) } else { [0.0, 0.0, -1.0] };
        let mut made = each(emissive, each(ambient, color(self.ambient), |a, b| a * b), |a, b| a + b);
        let mut shine = [0.0; 4];
        for light in &self.lights {
            let Some((way, strength)) = light.toward([x, y, z]) else { continue };
            let [own, gleam, around] = light.colors;
            let add = |sum: Rgba, light: Rgba, material: Rgba, share: f32| each(sum, each(light, material, |a, b| a * b), |sum, value| sum + share * value);
            made = add(made, around, ambient, strength);
            let facing = dot(seen.normal, way);
            if facing <= 0.0 {
                continue;
            }
            made = add(made, own, diffuse, strength * facing);
            let ([wx, wy, wz], [ex, ey, ez]) = (way, eye);
            let gloss = dot(seen.normal, unit([wx + ex, wy + ey, wz + ez]));
            if gloss > 0.0 {
                shine = add(shine, gleam, specular, strength * libm::powf(gloss.min(1.0), self.power));
            }
        }
        let held = |[red, green, blue, _]: Rgba, [_, _, _, alpha]: Rgba| [red, green, blue, alpha].map(|value| share(byte(value)));
        (held(made, diffuse), if self.shines { held(shine, specular) } else { own.1 })
    }
}
