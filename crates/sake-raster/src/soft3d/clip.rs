//! XYZ 系の頂点の clip 空間での z のクリッピングと、ビューポートへの投影。

use super::range::Colors;
use super::vertex::Vertex;
use super::range::{Bound, Corner, mixed, share, tinted};

/// clip 空間の頂点 — 透視割り前の位置と、描く色と uv。x と y は、w に対して 0 から w がビューポートの左下から右上になる。
#[derive(Clone, Copy)]
pub struct ClipVertex {
    /// 横。
    pub x: f32,
    /// 縦。
    pub y: f32,
    /// 深度 (w で割る前)。
    pub z: f32,
    /// 奥行き。
    pub w: f32,
    /// 色 (0xAARRGGBB)。
    pub color: u32,
    /// 鏡面の色。
    pub specular: u32,
    /// テクスチャの横の座標のビット。
    pub tu: u32,
    /// テクスチャの縦の座標のビット。
    pub tv: u32,
}

impl Corner for ClipVertex {
    // 実機は、左右にはみ出しても描画先の中だけに書く (guest/d3d7prims.golden の projected 05 01)。
    const SPILLS: bool = false;

    fn inside(&self, bound: Bound) -> f32 {
        match bound {
            Bound::Near => self.z,
            Bound::Far => self.w - self.z,
        }
    }

    fn met(bound: Bound, from: &Self, to: &Self) -> Self {
        // 実機は、境の外側の頂点から測る (guest/d3d7prims.golden の projected 05 01)。
        let (from, to) = if from.inside(bound) >= 0.0 { (to, from) } else { (from, to) };
        let share = share(bound, from, to);
        let mix = |start: f32, end: f32| mixed(start, end, share);
        let bits = |start: u32, end: u32| mix(f32::from_bits(start), f32::from_bits(end)).to_bits();
        Self {
            x: mix(from.x, to.x),
            y: mix(from.y, to.y),
            z: mix(from.z, to.z),
            w: mix(from.w, to.w),
            color: tinted(from.color, to.color, share),
            specular: tinted(from.specular, to.specular, share),
            tu: bits(from.tu, to.tu),
            tv: bits(from.tv, to.tv),
        }
    }

    // 境の上の点も描く (guest/d3d7prims.golden の projected 01)。
    fn unseen(_corners: &[Self]) -> bool {
        false
    }

    fn shown(&self) -> bool {
        [Bound::Near, Bound::Far].iter().all(|&bound| self.inside(bound) >= 0.0)
    }

    fn colors(&self) -> Colors {
        Colors { color: self.color, specular: self.specular }
    }

    fn colored(self, Colors { color, specular }: Colors) -> Self {
        Self { color, specular, ..self }
    }

    fn placed(&self, screen: &Screen) -> Option<Vertex> {
        if !self.w.is_finite() || self.w == 0.0 {
            return None;
        }
        let rhw = 1.0 / self.w;
        Some(Vertex { at: screen.placed([self.x, self.y], rhw), z: self.z * rhw, rhw, color: self.color, specular: self.specular, texture: [self.tu, self.tv].map(f32::from_bits) })
    }
}

/// 小さい正の整数を正確に浮動小数点へ — u16 に収まらなければ 0。
#[must_use]
pub fn small_f32(value: u32) -> f32 {
    match u16::try_from(value) {
        Ok(value) => f32::from(value),
        Err(_) => 0.0,
    }
}

/// ビューポート (D3DVIEWPORT7 の左上・幅・高さ) から画面の座標への写し。
#[derive(Clone, Copy)]
pub struct Screen {
    /// 左の端の x。
    left: f32,
    /// 下の端の y。
    bottom: f32,
    width: f32,
    height: f32,
}

impl Screen {
    /// 装置のビューポートの語 (左・上・幅・高さ・最小 z・最大 z) から。
    ///
    /// # 契約
    /// - 後: 左と下の端に 10^-6 を足して丸め、大きさを浮動小数点にした写し @test(sake::guests d3d7place::the_default_host_matches_windows)
    #[must_use]
    pub fn of(viewport: &[u32; 6]) -> Self {
        Self::shifted(viewport, 1.0e-6)
    }

    /// Direct3D 5・6 の装置のビューポートから。[`Screen::of`] と違い、端をずらさない
    /// (ずらすと、右の端の画素が実機より一つ少ない)。
    ///
    /// # 契約
    /// - 後: 端がそのままの写し @test(sake::guests d3d6draw::the_default_host_matches_windows)
    #[must_use]
    pub fn early(viewport: &[u32; 6]) -> Self {
        Self::shifted(viewport, 0.0)
    }

    fn shifted(viewport: &[u32; 6], nudge: f32) -> Self {
        let [left, top, width, height, _, _] = viewport.map(small_f32);
        Self { left: left + nudge, bottom: top + height + nudge, width, height }
    }

    /// 左下が 0、右上が 1 の座標 `unit` (割る前) を、w の逆数 `rhw` で割って画面の座標にする。
    ///
    /// # 契約
    /// - 後: 画面の (x, y)。割ってから大きさを掛け、端から測る @test(sake::guests d3d7place::the_default_host_matches_windows)
    #[must_use]
    pub fn placed(&self, [x, y]: [f32; 2], rhw: f32) -> [f32; 2] {
        [self.left + x * rhw * self.width, self.bottom - y * rhw * self.height]
    }
}
