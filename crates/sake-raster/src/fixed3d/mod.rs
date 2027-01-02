//! 固定の機能の三次元の描画: 頂点から描く先の画素までの計算。装置にも状態の番号にも依らず、解いた形だけを受け取る。
//!
//! Direct3D の実行系が CI の Windows の描画装置 (Microsoft Basic Render Driver) で出す画素とビットまで同じ。規則は kikizake の
//! spec/d3d9draw.txt (節 D3D9.*) が測り、`sake-ci kikizake` の d3d8draw の組が、記録した全ての場合をここと照らす。
//!
//! 流れ: [`vertex`] が頂点を画面に置き、[`draw`] が形に組み、[`triangle`]・[`segment`] が ([`clip`] で) 切り、[`cover`]・[`line`] が画素を選び、[`plane`] が値を補間し、
//! [`stage`] がテクスチャ ([`texture`]) と混ぜ、[`pixel`] が試して描く先へ書く。

mod aniso;
mod blend;
mod block;
mod camera;
pub(crate) mod clip;
mod color;
pub(crate) mod cover;
mod cube;
mod draw;
mod format;
mod generation;
mod layout;
mod length;
mod light;
pub(crate) mod line;
pub(crate) use self::line::Line;
pub mod lines;
mod mip;
mod pixel;
mod plane;
mod process;
mod program;
mod segment;
mod shape;
mod space;
mod span;
mod stage;
mod texgen;
mod texture;
mod triangle;
pub(crate) mod vertex;
mod words;

#[cfg(kani)]
mod proofs;

pub use self::blend::{Blend, BlendCodes};
pub use self::block::Block;
pub use self::camera::{Camera, Placed};
pub(crate) use self::block::texel;
pub use self::draw::{Cull, Fill, Pipeline};
pub use self::generation::Generation;
pub use self::shape::Shape;
pub use self::format::{Format, Rows};
pub use self::layout::Layout;
pub use self::light::{Light, Lighting, Source};
pub use self::mip::Mips;
pub use self::pixel::{AlphaTest, Compare, Depth, Depths, Fog, FogMode, FogRange, Grain, Output, Stencil, StencilOp, Target};
pub use self::process::{Process, Shaded};
pub use self::program::{CONSTANTS, Fetch, Issue, Lookup, Modifier, Operand, Operation, Phase, PixelProgram, Register, SAMPLERS, Scale, Step, TEMPS, TexOrigin, TexSource};
pub use self::space::{Haze, Space};
pub use self::stage::Stage;
pub use self::texgen::{CoordinateCodes, Coordinates, Matrix};
pub use self::texture::{Address, Filter, FilterCodes, Level, Body, Side, Solid, Texture, Key};
pub(crate) use self::texture::bilinear;
pub use self::vertex::{PointRule, View};
pub use self::words::{fvf_stride, mat_mul};
