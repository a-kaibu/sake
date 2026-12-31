//! 描画命令の記録の表。並びの約束は [`super`] と同じ。

use crate::d2d1::object::querying;
use sake_d2d1_core::unknown::QueryInterface;
use crate::d2d1::object::droppings;
use sake_d2d1_core::release::Release;
use crate::d2d1::figures::counting;
use sake_d2d1_core::unknown::add_ref;
use crate::d2d1::lists::listing;
use sake_d2d1_core::lists as calls;

use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};
use crate::d2d1::held::held;
use sake_d2d1_core::held as held_calls;

/// 描画命令の記録。
pub static ID2D1COMMANDLIST: Interface = Interface {
    module: sake::win::api::Dll::D2d1,
    name: "ID2D1CommandList",
    slots: &[
        Slot::Api(api!(D2d1, "ID2D1CommandList::QueryInterface", narrow step(querying) QueryInterface)),
        Slot::Api(api!(D2d1, "ID2D1CommandList::AddRef", narrow pure(counting) add_ref)),
        Slot::Api(api!(D2d1, "ID2D1CommandList::Release", narrow step(droppings) Release)),
        Slot::Api(api!(D2d1, "ID2D1CommandList::GetFactory", narrow pure(held) held_calls::get_factory)),
        Slot::Missing("ID2D1CommandList::Stream"),
        Slot::Api(api!(D2d1, "ID2D1CommandList::Close", narrow pure(listing) calls::close)),
    ],
};
