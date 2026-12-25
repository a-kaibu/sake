//! DirectDraw の面の画素の純粋な計算: 形式と並び、塗りつぶしと転送、形式の変換と色のキー。
//!
//! 画素のバイト列だけを受け取る。面を持つ DLL が、ゲストのメモリから帯を読み、ここで書き換え、書き戻す。

pub mod blit;
pub mod plane;
pub mod tint;
#[cfg(kani)]
pub mod proofs;
