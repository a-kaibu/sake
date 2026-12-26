//! シェーダーのバイトコードの解析: 入れ物 (DXBC)、反映の情報、逆アセンブル、HLSL の前処理。バイト列だけを見る。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod assemble;
pub mod body;
pub mod container;
pub mod disassemble;
pub mod dxbc;
pub mod part;
pub mod preprocess;
pub mod program;
pub mod reflection;
pub mod resources;
pub mod signature;
pub mod validate;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
