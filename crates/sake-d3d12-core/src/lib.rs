//! Direct3D 12 (d3d12.dll) の処理: 装置の作成、根の署名 (root signature) の直列化と読み戻し、入口が返すオブジェクト。
//!
//! この crate は `sake` を引かない。処理の関数 ([`calls`]) は、状態 ([`object::Runtime`]) とゲストのメモリの口を借りて答えを返し、区画やブロックを
//! 作る・消す、アダプターの方法を呼ぶことは頼みにして返す。頼みを運ぶのは `sake-d3d12` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod calls;
pub mod cases;
pub mod compiler;
pub mod device;
pub mod object;
pub mod root;
