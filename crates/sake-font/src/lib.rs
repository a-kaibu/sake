//! フォントの計算: TrueType の解析、ヒンティング命令の実行、ClearType の描画、埋め込みのビットマップ。フォントのバイト列だけを見る。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod bytecode;
pub mod cleartype;
pub mod design;
pub mod strike;
pub mod sysface;
pub mod ttf;
