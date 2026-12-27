//! オブジェクトを持たない状態の置き場所。

use super::Key;

/// 値がオブジェクトを持たない状態の番号。持つ状態は留めを数える所で据える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// 変換の行列。
    Transform(u32),
    /// 材質。
    Material,
    /// ビューポート。
    Viewport,
    /// 光。
    Light(u32),
    /// 光を点けているか。
    LightOn(u32),
    /// 切り取りの面。
    Plane(u32),
    /// 今のパレットの番号。
    Palette,
    /// 描画の状態。
    Render(u32),
    /// 段の状態 (段と状態の番号)。
    Stage(u32, u32),
    /// 頂点シェーダーの番号か頂点の形。
    VertexShader,
    /// 画素シェーダーの番号。
    PixelShader,
    /// 頂点シェーダーの定数。
    VertexConstant(u32),
    /// 画素シェーダーの定数。
    PixelConstant(u32),
}

impl From<Fixed> for Key {
    fn from(fixed: Fixed) -> Self {
        match fixed {
            Fixed::Transform(index) => Key::Transform(index),
            Fixed::Material => Key::Material,
            Fixed::Viewport => Key::Viewport,
            Fixed::Light(index) => Key::Light(index),
            Fixed::LightOn(index) => Key::LightOn(index),
            Fixed::Plane(index) => Key::Plane(index),
            Fixed::Palette => Key::Palette,
            Fixed::Render(number) => Key::Render(number),
            Fixed::Stage(stage, state) => Key::Stage(stage, state),
            Fixed::VertexShader => Key::VertexShader,
            Fixed::PixelShader => Key::PixelShader,
            Fixed::VertexConstant(register) => Key::VertexConstant(register),
            Fixed::PixelConstant(register) => Key::PixelConstant(register),
        }
    }
}
