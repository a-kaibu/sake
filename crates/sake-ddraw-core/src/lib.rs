//! DirectDraw と Direct3D 1〜7 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-ddraw` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod attach;
pub mod between;
pub mod blt;
pub mod borrow;
pub mod buffers;
pub mod caps;
pub mod cases;
pub mod clippers;
pub mod codes;
pub mod cover;
pub mod create;
pub mod creation;
pub mod depth;
pub mod device7;
pub mod devices;
pub mod directdraw;
pub mod display;
pub mod draw;
pub mod drivers;
pub mod effects;
pub mod enumeration;
pub mod execute;
pub mod faces;
pub mod figures;
pub mod flip;
pub mod fog;
pub mod gamma;
pub mod hal;
pub mod handles;
pub mod held;
pub mod lamps;
pub mod legacy;
pub mod listing;
pub mod lock;
pub mod matrices;
pub mod objects;
pub mod palette;
pub mod pick;
pub mod planes;
pub mod planning;
#[cfg(kani)]
mod proofs;
pub mod quads;
pub mod release;
pub mod sampling;
pub mod scene;
pub mod hosted;
pub mod making;
pub mod search;
pub mod sizes;
pub mod spheres;
pub mod states;
pub mod surface;
pub mod tables;
pub mod texels;
pub mod tracking;
pub mod transfer;
pub mod transformed;
pub mod unlink;
pub mod vertices;
pub mod view;
pub mod wire;
