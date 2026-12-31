//! IDirect3DDevice7 のレンダーステート・ビューポート・変換・描画先の管理。

mod clipping;
pub(in crate::ddraw) use clipping::load;

use sake_ddraw_core::quads::placed_at;
use sake_raster::geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{ComObject, Flags};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, read_rect, read_words, surface};
use super::super::transfer::load as load_surface;
use super::device7;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::Reply;
