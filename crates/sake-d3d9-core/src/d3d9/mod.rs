//! Direct3D 9 だけの計算と状態。

pub mod adapter;
pub mod bits;
pub mod entry;
pub mod factory;
pub mod plain;
pub mod clear;
pub mod buffers;
pub mod blit;
pub mod block;
pub mod calling;
pub mod cases;
pub mod chain;
pub mod copy;
pub mod declaration;
pub mod device;
pub mod draw;
pub mod form;
pub mod image;
pub mod indices;
pub mod layout;
pub mod level;
pub mod locking;
pub mod lookup;
pub mod making;
pub mod object;
pub mod present;
#[cfg(kani)]
mod proofs;
pub mod query;
pub mod reset;
pub mod resource;
pub mod scale;
pub mod setting;
pub mod shader;
pub mod leveling;
pub mod sizes;
pub mod state;
pub mod surface;
pub mod targets;
pub mod tally;
pub mod texture;
pub mod texturing;
pub mod validator;
pub mod window;
#[cfg(test)]
mod world;
