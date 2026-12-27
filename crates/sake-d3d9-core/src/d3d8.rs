//! Direct3D 8 だけの計算と状態。

pub mod adapter;
pub mod address;
pub mod block;
pub mod blocks;
pub mod bound;
pub mod buffer;
pub mod cases;
pub mod clear;
pub mod copy;
pub mod cursor;
pub mod declared;
pub mod device;
pub mod factory;
pub mod feed;
pub mod fixed;
pub mod held;
pub mod draw;
pub mod image;
pub mod lock;
pub mod misc;
pub mod pipeline;
pub mod present;
pub mod query;
pub mod render;
pub mod resource;
pub mod shaded;
pub mod shader;
pub mod shading;
#[cfg(kani)]
mod proofs;
pub mod state;
pub mod surfaces;
pub mod targets;
pub mod texture;
pub mod update;
mod words;
