//! 道筋から作る項目の `IShellItem` の表。処理は [`sake_shell32_core::item::calls`]。

use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};
use sake_shell32_core::com::{add_ref, query_interface, release};
use sake_shell32_core::item::calls::{Items, bind_to_handler, compare, get_attributes, get_display_name, get_parent};

use super::calls::lent;

/// IShellItem (並びは shobjidl_core.h の宣言の順)。
pub(super) static ISHELLITEM: Interface = Interface {
    module: Dll::Shell32,
    name: "IShellItem",
    slots: &[
        Slot::Api(api!(Shell32, "IShellItem::QueryInterface", pure(mut lent) query_interface::<Items>)),
        Slot::Api(api!(Shell32, "IShellItem::AddRef", pure(mut lent) add_ref::<Items>)),
        Slot::Api(api!(Shell32, "IShellItem::Release", pure(mut lent) release::<Items>)),
        Slot::Api(api!(Shell32, "IShellItem::BindToHandler", pure(mut lent) bind_to_handler)),
        Slot::Api(api!(Shell32, "IShellItem::GetParent", pure(mut lent) get_parent)),
        Slot::Api(api!(Shell32, "IShellItem::GetDisplayName", pure(mut lent) get_display_name)),
        Slot::Api(api!(Shell32, "IShellItem::GetAttributes", pure(mut lent) get_attributes)),
        Slot::Api(api!(Shell32, "IShellItem::Compare", pure(mut lent) compare)),
    ],
};

/// IUnknown として渡すポインタの表。
pub(super) static IUNKNOWN: Interface = Interface {
    module: Dll::Shell32,
    name: "IShellItem の IUnknown",
    slots: &[
        Slot::Api(api!(Shell32, "IShellItem::QueryInterface", pure(mut lent) query_interface::<Items>)),
        Slot::Api(api!(Shell32, "IShellItem::AddRef", pure(mut lent) add_ref::<Items>)),
        Slot::Api(api!(Shell32, "IShellItem::Release", pure(mut lent) release::<Items>)),
    ],
};
