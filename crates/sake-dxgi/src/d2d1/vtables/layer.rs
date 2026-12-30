//! ID2D1Layer の仮想関数の表。

use sake_d3d11_core::lives::Id;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::brush::view::values;
use sake::win::api::api;
use sake_d2d1_core::values as brush_values;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::object::query_interface;
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// レイヤー。
pub static ID2D1LAYER: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Layer",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Layer::QueryInterface", portable query_interface)),
        Slot::Api(api!(D2d1, "ID2D1Layer::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Layer::Release", step(droppings) Release<Id>)),
        Slot::Api(api!(D2d1, "ID2D1Layer::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Api(api!(D2d1, "ID2D1Layer::GetSize", narrow pure(values) brush_values::get_layer_size)),
    ],
};
