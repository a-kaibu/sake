//! 頂点ごとの霧の係数を鏡面の色のアルファに置く。表の霧 (FOGTABLEMODE) があるときは、どれも使わない。
//!
//! Direct3D 5・6 のソフトウェアの装置は、光の状態の FOGMODE がどの様式でも直線の霧にする (guest/d3d6fog.golden)。Direct3D 7 は
//! FOGVERTEXMODE の様式のとおりで、RANGEFOGENABLE なら視点からの距離を使う (guest/d3d7vfog.golden)。どちらも視点の座標で測る。

use sake_num::by_byte;
use sake_raster::single::trunc_i32;

/// 霧の濃くなり方。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    Linear { start: f32, end: f32 },
    Exponential { density: f32 },
    Squared { density: f32 },
}

/// 頂点の霧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VertexFog {
    curve: Curve,
    /// 視点からの距離を使う。使わないなら視点の座標の z。
    ranged: bool,
}

impl VertexFog {
    /// Direct3D 5・6 の光の状態 (添字は D3DLIGHTSTATETYPE) の霧。FOGMODE (4) が 0 なら無く、頂点の持つアルファがそのまま係数になる。
    #[must_use]
    pub const fn of_light_states(light_states: &[u32; 9]) -> Option<Self> {
        let [_, _, _, _, mode, start, end, ..] = *light_states;
        if mode == 0 { None } else { Some(Self { curve: Curve::Linear { start: f32::from_bits(start), end: f32::from_bits(end) }, ranged: false }) }
    }

    /// Direct3D 7 の描画の状態の霧。FOGVERTEXMODE (140) が 1 から 3 でなければ無い。
    #[must_use]
    pub fn of_states(states: &[u32; 256]) -> Option<Self> {
        let single = |at: u8| f32::from_bits(*by_byte(states, at));
        let curve = match *by_byte(states, 140) {
            1 => Curve::Exponential { density: single(38) },
            2 => Curve::Squared { density: single(38) },
            3 => Curve::Linear { start: single(36), end: single(37) },
            _ => return None,
        };
        Some(Self { curve, ranged: *by_byte(states, 48) != 0 })
    }

    /// 視点の座標 `at` の係数 (255 が元の色、0 が霧の色)。直線の霧は、始めより手前は 255、そうでなく終わりより奥は 0。始めと終わりが
    /// 逆でも、この順に比べる。
    #[must_use]
    pub fn factor(self, at: [f32; 3]) -> u8 {
        let [x, y, z] = at;
        let depth = if self.ranged { libm::sqrtf(x * x + y * y + z * z) } else { z };
        let part = match self.curve {
            Curve::Linear { start, .. } if depth < start => 1.0,
            Curve::Linear { end, .. } if depth > end => 0.0,
            Curve::Linear { start, end } => (end - depth) / (end - start),
            Curve::Exponential { density } => libm::expf(-density * depth),
            Curve::Squared { density } => libm::expf(-(density * depth) * (density * depth)),
        };
        let [byte, ..] = trunc_i32((part * 255.0).round_ties_even()).clamp(0, 255).to_le_bytes();
        byte
    }

    /// 鏡面の色のアルファを、視点の座標 `at` の係数に置き換える。
    #[must_use]
    pub fn applied(self, specular: u32, at: [f32; 3]) -> u32 {
        specular & 0x00ff_ffff | u32::from(self.factor(at)) << 24
    }
}

#[cfg(test)]
mod tests;
