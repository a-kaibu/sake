//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版) の表の行。
//!
//! 規則は [`sake_winfiles::resupdate`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::resupdate::{rewriting, updating};
use sake_winfiles::resupdate::rewriting::{BeginUpdateResourceA, BeginUpdateResourceW, EndUpdateResource};
use sake_winfiles::resupdate::{update_resource_a, update_resource_w};

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "BeginUpdateResourceA", narrow step(rewriting) BeginUpdateResourceA),
    api!(Kernel32, "BeginUpdateResourceW", narrow step(rewriting) BeginUpdateResourceW),
    api!(Kernel32, "UpdateResourceA", narrow pure(updating) update_resource_a),
    api!(Kernel32, "UpdateResourceW", narrow pure(updating) update_resource_w),
    api!(Kernel32, "EndUpdateResourceA", narrow step(rewriting) EndUpdateResource),
    api!(Kernel32, "EndUpdateResourceW", narrow step(rewriting) EndUpdateResource),
];
