//! シェーダと頂点の並び (ID3D11InputLayout) を作り、文脈に結び付ける方法。

pub(crate) use sake_d3d11_core::object::parts::Shader;

use sake::win::args::{ComObject, DataLength};
use super::Kind as Child;
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach};
use sake_d3d11_core::dxbc::Stage;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, put};
use crate::dxgi::Dxgi;
mod stages;
pub(super) use stages::*;

