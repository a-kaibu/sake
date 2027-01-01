//! Direct2D の図形の計算: 実数の演算、行列、輪郭、線の縁、塗り。状態も OS も知らない。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod arc;
pub mod blend;
pub mod between;
pub mod blit;
pub mod brush;
pub mod chord;
pub mod color;
pub mod cover;
pub mod dash;
pub mod dashed;
pub mod effect;
pub mod figure;
pub mod fine;
pub mod flat;
pub mod form;
pub mod frame;
pub mod image;
pub mod layer;
pub mod letters;
pub mod lined;
pub mod marks;
pub mod matrix;
pub mod paint;
pub mod path;
pub mod pen;
pub mod picture;
pub mod queue;
pub mod rail;
pub mod ramp;
pub mod real;
pub mod scan;
pub mod scene;
pub mod smooth;
pub mod strip;
pub mod stroke;
pub mod tile;
pub mod widen;

/// 図形の計算が答えを決められない入力。sake は Direct2D の扱わない使い方にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// NaN の位置の色で塗るグラデーション
    GradientPosition,
    /// 一つの輪郭に 65536 を超える点と間を置く点線
    LongDashes,
    /// 作れるか測っていない画素の形式
    UnmeasuredFormat,
    /// 色を 1 バイトずつ持たない形式の描画先とビットマップで描く方法
    UnpaintedFormat,
    /// 縁の座標が単精度の計算であふれる長方形と切り抜きと、塗れる範囲から遠い線の縁
    WideDrawing,
    /// ビットマップか色の表の位置が固定小数点の数に入らない描画
    WideSampling,
    /// 描画先の変換とブラシの変換が共に傾ける、ビットマップのブラシの塗り
    CompoundShear,
    /// 曲線の端が中身の範囲の中で、制御点だけが外へ出る覆う図形のレイヤー
    MaskHull,
}
