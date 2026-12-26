//! Direct3D 5・6 の光の状態の霧。ソフトウェアの装置は FOGMODE がどの様式でも、視点の座標の z から直線の係数を頂点ごとに出して、
//! 鏡面の色のアルファに置く。濃さは見ない (guest/d3d6fog.golden)。

use sake_raster::single::trunc_i32;

/// 光の状態の霧の始めと終わり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VertexFog {
    start: f32,
    end: f32,
}

impl VertexFog {
    /// 光の状態 (添字は D3DLIGHTSTATETYPE) の霧。FOGMODE (4) が 0 なら無く、頂点の持つアルファがそのまま係数になる。
    #[must_use]
    pub const fn of(light_states: &[u32; 9]) -> Option<Self> {
        let [_, _, _, _, mode, start, end, ..] = *light_states;
        if mode == 0 { None } else { Some(Self { start: f32::from_bits(start), end: f32::from_bits(end) }) }
    }

    /// 視点の座標の `z` の係数 (255 が元の色、0 が霧の色)。始めより手前は 255、そうでなく終わりより奥は 0。始めと終わりが逆でも、この順に比べる。
    #[must_use]
    pub fn factor(self, z: f32) -> u8 {
        let part = if z < self.start {
            1.0
        } else if z > self.end {
            0.0
        } else {
            (self.end - z) / (self.end - self.start)
        };
        let [byte, ..] = trunc_i32((part * 255.0).round_ties_even()).clamp(0, 255).to_le_bytes();
        byte
    }

    /// 鏡面の色のアルファを、`z` の係数に置き換える。
    #[must_use]
    pub fn applied(self, specular: u32, z: f32) -> u32 {
        specular & 0x00ff_ffff | u32::from(self.factor(z)) << 24
    }
}

#[cfg(test)]
mod tests;
