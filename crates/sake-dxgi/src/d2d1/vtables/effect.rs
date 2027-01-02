//! エフェクトと、その出力の画像の表。並びの約束は [`super`] と同じ。

use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::{Release, SetInput};
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::brush::bitmap::swapping;
use crate::d2d1::effects::{outputs, tuning};
use sake_d2d1_core::effects::{self as calls, GetOutput};

use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// エフェクト。
pub static ID2D1EFFECT: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Effect",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Effect::QueryInterface", narrow step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Effect::AddRef", narrow pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Effect::Release", narrow step(droppings) Release)),
        Slot::Missing("ID2D1Effect::GetPropertyCount"),
        Slot::Missing("ID2D1Effect::GetPropertyName"),
        Slot::Missing("ID2D1Effect::GetPropertyNameLength"),
        Slot::Missing("ID2D1Effect::GetType"),
        Slot::Missing("ID2D1Effect::GetPropertyIndex"),
        Slot::Missing("ID2D1Effect::SetValueByName"),
        Slot::Api(api!(D2d1, "ID2D1Effect::SetValue", narrow pure(tuning) calls::set_value)),
        Slot::Missing("ID2D1Effect::GetValueByName"),
        Slot::Missing("ID2D1Effect::GetValue"),
        Slot::Missing("ID2D1Effect::GetValueSize"),
        Slot::Missing("ID2D1Effect::GetSubProperties"),
        Slot::Api(api!(D2d1, "ID2D1Effect::SetInput", narrow step(swapping) SetInput)),
        Slot::Api(api!(D2d1, "ID2D1Effect::SetInputCount", narrow pure(swapping) calls::set_input_count)),
        Slot::Api(api!(D2d1, "ID2D1Effect::GetInput", narrow pure(swapping) calls::get_input)),
        Slot::Api(api!(D2d1, "ID2D1Effect::GetInputCount", narrow pure(swapping) calls::get_input_count)),
        Slot::Api(api!(D2d1, "ID2D1Effect::GetOutput", narrow step(outputs) GetOutput)),
    ],
};

/// エフェクトの出力の画像。
pub static ID2D1IMAGE: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1Image",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1Image::QueryInterface", narrow step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1Image::AddRef", narrow pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1Image::Release", narrow step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1Image::GetFactory", narrow pure(held) held_calls::get_factory)),
    ],
};
