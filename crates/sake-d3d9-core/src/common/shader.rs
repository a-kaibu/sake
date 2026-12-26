//! Direct3D のシェーダーのコードを読み、実行する。状態を持たず、入力と定数から出力を作る。
//!
//! 版ごとの命令の並びは版の名前のモジュールに置く。どの版でも、レジスターの一つの値は四つの単精度の値で、数の扱いは [`lane`] にまとめる。

pub mod input;
pub mod lane;
pub mod vs;

/// レジスターの一つの値 (x, y, z, w)。
pub type Value = [f32; 4];

/// コードを受けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 実機が D3DERR_INVALIDCALL を返す。
    Invalid,
    /// 答えを測っていない語。
    Unmeasured,
}
