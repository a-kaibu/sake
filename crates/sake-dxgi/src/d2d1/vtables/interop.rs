//! 描画先の ID2D1GdiInteropRenderTarget の仮想関数の表。並びの約束は [`super::super`] と同じ。

use sake_d3d11_core::lives::Id;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::object::query_interface;
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// 描画先の ID2D1GdiInteropRenderTarget。
pub static ID2D1GDIINTEROPRENDERTARGET: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1GdiInteropRenderTarget",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1GdiInteropRenderTarget::QueryInterface", portable query_interface)),
        Slot::Api(api!(D2d1, "ID2D1GdiInteropRenderTarget::AddRef", pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1GdiInteropRenderTarget::Release", step(droppings) Release<Id>)),
        Slot::Missing("ID2D1GdiInteropRenderTarget::GetDC"),
        Slot::Missing("ID2D1GdiInteropRenderTarget::ReleaseDC"),
    ],
};
