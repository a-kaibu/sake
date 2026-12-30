//! ビットマップのブラシの表。並びの約束は [`super`] と同じ。

use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::brush::bitmap::{bitmap_brushes, swapping};
use sake_d2d1_core::release::SetBitmap;

use crate::d2d1::brush::view::values;
use sake::win::api::api;
use sake_d2d1_core::values as brush_values;
use sake::win::ole32::com::{Interface, Slot};
use sake_d2d1_core::bbrush as calls;
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// ビットマップのブラシ。
pub static ID2D1BITMAPBRUSH: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1BitmapBrush",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::QueryInterface", narrow step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::AddRef", narrow pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::Release", narrow step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetOpacity", narrow pure(values) brush_values::set_opacity)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetTransform", narrow pure(values) brush_values::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetOpacity", narrow pure(values) brush_values::get_opacity)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetTransform", narrow pure(values) brush_values::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetExtendModeX", pure(bitmap_brushes) calls::set_extend_mode_x)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetExtendModeY", pure(bitmap_brushes) calls::set_extend_mode_y)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetInterpolationMode", pure(bitmap_brushes) calls::set_interpolation_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::SetBitmap", narrow step(swapping) SetBitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetExtendModeX", pure(bitmap_brushes) calls::get_extend_mode_x)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetExtendModeY", pure(bitmap_brushes) calls::get_extend_mode_y)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetInterpolationMode", pure(bitmap_brushes) calls::get_interpolation_mode)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush::GetBitmap", narrow pure(held) held_calls::get_brush_bitmap)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush1::SetInterpolationMode1", pure(bitmap_brushes) calls::set_interpolation_mode1)),
        Slot::Api(api!(D2d1, "ID2D1BitmapBrush1::GetInterpolationMode1", pure(bitmap_brushes) calls::get_interpolation_mode1)),
    ],
};
