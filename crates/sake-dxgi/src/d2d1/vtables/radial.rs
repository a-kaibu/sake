//! 円形グラデーションのブラシの表。並びの約束は [`super`] と同じ。



use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::brush::view::values;
use sake::win::api::api;
use sake_d2d1_core::values as brush_values;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// 円形グラデーションのブラシ。
pub static ID2D1RADIALGRADIENTBRUSH: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RadialGradientBrush",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::QueryInterface", narrow step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::AddRef", narrow pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::Release", narrow step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetOpacity", narrow pure(values) brush_values::set_opacity)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetTransform", narrow pure(values) brush_values::set_transform)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetOpacity", narrow pure(values) brush_values::get_opacity)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetTransform", narrow pure(values) brush_values::get_transform)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetCenter", narrow pure(values) brush_values::set_center)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetGradientOriginOffset", narrow pure(values) brush_values::set_gradient_origin_offset)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetRadiusX", narrow pure(values) brush_values::set_radius_x)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetRadiusY", narrow pure(values) brush_values::set_radius_y)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetCenter", narrow pure(values) brush_values::get_center)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetGradientOriginOffset", narrow pure(values) brush_values::get_gradient_origin_offset)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetRadiusX", narrow pure(values) brush_values::get_radius_x)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetRadiusY", narrow pure(values) brush_values::get_radius_y)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetGradientStopCollection", narrow pure(values) brush_values::get_radial_stop_collection)),
    ],
};
