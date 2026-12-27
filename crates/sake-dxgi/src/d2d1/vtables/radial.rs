//! 円形グラデーションのブラシの表。並びの約束は [`super`] と同じ。

use crate::d2d1::brush::radial::{get_center, get_gradient_origin_offset, get_radial_stop_collection, get_radius_x, get_radius_y, set_center, set_gradient_origin_offset, set_radius_x, set_radius_y};
use crate::d2d1::brush::{get_opacity, get_transform as brush_get_transform, set_opacity, set_transform as brush_set_transform};
use crate::d2d1::factory::get_factory;
use crate::d2d1::object::{add_ref, query_interface, release};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// 円形グラデーションのブラシ。
pub static ID2D1RADIALGRADIENTBRUSH: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1RadialGradientBrush",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::QueryInterface", query_interface)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::AddRef", add_ref)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::Release", release)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetFactory", get_factory)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetOpacity", set_opacity)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetTransform", brush_set_transform)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetOpacity", get_opacity)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetTransform", brush_get_transform)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetCenter", set_center)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetGradientOriginOffset", set_gradient_origin_offset)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetRadiusX", set_radius_x)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::SetRadiusY", set_radius_y)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetCenter", get_center)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetGradientOriginOffset", get_gradient_origin_offset)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetRadiusX", get_radius_x)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetRadiusY", get_radius_y)),
        Slot::Api(api!(D2d1, "ID2D1RadialGradientBrush::GetGradientStopCollection", get_radial_stop_collection)),
    ],
};
