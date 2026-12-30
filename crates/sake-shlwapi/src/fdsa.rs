//! 大きさの決まった要素の動く配列 FDSA (序数 208 から 211) の表。処理は `sake_shlwapi_core::fdsa::calls` にある。

use sake::win::api::{Api, api};
use sake_shlwapi_core::fdsa::calls::{Destroy, InsertItem, fdsa_delete_item, fdsa_initialize};

use super::needs;

/// 動く配列の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "FDSA_DeleteItem", pure(needs::guest) fdsa_delete_item),
    api!(Shlwapi, "FDSA_Destroy", step(needs::guest) Destroy),
    api!(Shlwapi, "FDSA_Initialize", pure(needs::guest) fdsa_initialize),
    api!(Shlwapi, "FDSA_InsertItem", step(needs::guest) InsertItem),
];
