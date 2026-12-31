//! ウィンドウのプロパティの保管所の `IPropertyStore` の表。処理は [`sake_shell32_core::store::calls`]。

use sake::win::api::{Dll, api};
use sake::win::ole32::com::{Interface, Slot};
use sake_shell32_core::com::{add_ref, query_interface, release};
use sake_shell32_core::store::calls::{Stored, commit, get_at, get_count, get_value, set_value};

use super::calls::lent;

/// IPropertyStore (並びは propsys.h の宣言の順)。
pub(super) static IPROPERTYSTORE: Interface = Interface {
    module: Dll::Shell32,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Shell32, "IPropertyStore::QueryInterface", narrow pure(mut lent) query_interface::<Stored>)),
        Slot::Api(api!(Shell32, "IPropertyStore::AddRef", narrow pure(mut lent) add_ref::<Stored>)),
        Slot::Api(api!(Shell32, "IPropertyStore::Release", narrow pure(mut lent) release::<Stored>)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetCount", narrow pure(mut lent) get_count)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetAt", narrow pure(mut lent) get_at)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetValue", narrow pure(mut lent) get_value)),
        Slot::Api(api!(Shell32, "IPropertyStore::SetValue", narrow pure(mut lent) set_value)),
        Slot::Api(api!(Shell32, "IPropertyStore::Commit", narrow pure(mut lent) commit)),
    ],
};

/// IUnknown として渡すポインタの表 (IPropertyStore の表の初めの三つと同じ)。
pub(super) static IUNKNOWN: Interface = Interface {
    module: Dll::Shell32,
    name: "IPropertyStore の IUnknown",
    slots: &[
        Slot::Api(api!(Shell32, "IPropertyStore::QueryInterface", narrow pure(mut lent) query_interface::<Stored>)),
        Slot::Api(api!(Shell32, "IPropertyStore::AddRef", narrow pure(mut lent) add_ref::<Stored>)),
        Slot::Api(api!(Shell32, "IPropertyStore::Release", narrow pure(mut lent) release::<Stored>)),
    ],
};
