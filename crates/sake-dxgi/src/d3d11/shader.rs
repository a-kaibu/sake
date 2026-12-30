//! シェーダと頂点の並び (ID3D11InputLayout) を作り、文脈に結び付ける方法。

pub(crate) use sake_d3d11_core::object::parts::Shader;
use sake_d3d11_core::address::Table;
use std::rc::Rc;

use sake::win::args::{ComObject, DataLength};
use super::Kind as Child;
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach};
use super::create::failed;
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::dxbc::{Stage, parse, signature};
use sake_d3d11_core::vertices::{Element, matched};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, make_shown, put};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::ten::shader_model;
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;
use sake_raster::shading::program::reader;
mod create;
mod stages;
pub(super) use create::*;
pub(super) use stages::*;

/// 測った要素の数の上限。
const MOST_ELEMENTS: u32 = 32;

/// 読む意味の名前の長さの上限。
const LONGEST_NAME: usize = 256;
