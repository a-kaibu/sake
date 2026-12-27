//! 面の画素の規則の性質: 行の幅は一行のバイト数を 8 の倍数に切り上げた数、塗りつぶしは矩形の中だけを変える、整数倍の転送は画素を繰り返す
//! 単純な模型と同じ、色のキーの画素は書かない、拡大・縮小・鏡映・クリップ・同じ面の中の転送と、表示装置の変換・キーは、画素を一つずつ決める模型と同じ。

#![cfg(test)]

mod formats;
mod geometry;
mod model;
mod transfers;

use proptest::prelude::*;
use sake_raster::geom::{Point, Size};
use sake_raster::surface::blit::{Along, Means, Mirror, Scale, Source, Transfer, Within, clear_high_bits, copy_units, fill, scale_index, stretch, within, Masked, fill_masked};
use sake_raster::surface::plane::{Cell, Format, Plane, Rect, Unit};
use sake_raster::surface::tint::{Key, Tint};
use model::*;
