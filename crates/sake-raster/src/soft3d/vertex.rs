//! 画面の座標の頂点。

/// 画面の座標の頂点。
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    /// 画面の位置。
    pub at: [f32; 2],
    /// 深度。
    pub z: f32,
    /// 奥行きの逆数。テクスチャの座標はこれで割り戻す。
    pub rhw: f32,
    /// 色 (0xAARRGGBB)。
    pub color: u32,
    /// 鏡面の色。アルファは頂点フォグの係数 (0 が霧いっぱい、255 が素通し)。
    pub specular: u32,
    /// テクスチャの座標。
    pub texture: [f32; 2],
}
