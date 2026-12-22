//! 固定の機能の三次元の描画: 頂点から描く先の画素までの計算。装置にも状態の番号にも依らず、解いた形だけを受け取る。
//!
//! Direct3D の実行系が CI の Windows の描画装置 (Microsoft Basic Render Driver) で出す画素とビットまで同じ。規則は kikizake の
//! spec/d3d9draw.txt (節 D3D9.*) が測り、scripts/ci/kikizake.py の d3d8draw の組が、記録した全ての場合をここと照らす。
//!
//! 流れ: [`vertex`] が頂点を画面に置き、[`draw`] が形に組み、[`triangle`]・[`segment`] が ([`clip`] で) 切り、[`cover`]・[`line`] が画素を選び、[`plane`] が値を補間し、
//! [`stage`] がテクスチャ ([`texture`]) と混ぜ、[`pixel`] が試して描く先へ書く。

mod aniso;
mod blend;
mod block;
mod clip;
mod color;
mod cover;
mod draw;
mod format;
mod layout;
mod length;
mod light;
mod line;
mod mip;
mod pixel;
mod plane;
mod process;
mod segment;
mod space;
mod stage;
mod texgen;
mod texture;
mod triangle;
mod vertex;

#[cfg(kani)]
mod proofs;

pub(in crate::win) use self::blend::Blend;
pub(in crate::win) use self::draw::{Cull, Fill, Pipeline, Shape};
pub(in crate::win) use self::format::Format;
pub(in crate::win) use self::layout::Layout;
pub(in crate::win) use self::light::{Light, Lighting, Source};
pub(in crate::win) use self::mip::Mips;
pub(in crate::win) use self::pixel::{AlphaTest, Compare, Depth, Depths, Fog, FogMode, Grain, Output, Stencil, StencilOp, Target};
pub(in crate::win) use self::process::Process;
pub(in crate::win) use self::space::{Haze, Space};
pub(in crate::win) use self::stage::Stage;
pub(in crate::win) use self::texgen::{Coordinates, Matrix};
pub(in crate::win) use self::texture::{Address, Filter, Level, Texture};
pub(in crate::win) use self::vertex::{PointRule, View};
