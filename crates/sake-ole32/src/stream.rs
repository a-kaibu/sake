//! HGLOBAL の上の流れ (ole32 の `CreateStreamOnHGlobal`・`GetHGlobalFromStream` と IStream) の表と、流れの関数の頼みの運び方。
//! 決まりと計算は [`sake_ole32_core::hstream`]。

use sake::win::api::{Api, api};
use sake::win::ole32::com::{Interface, Slot};
use sake_ole32_core::hstream::calls::{add_ref, commit, get_hglobal_from_stream, query_interface, region, revert, seek, stat};
use sake_ole32_core::hstream::life::{Create, Release, Twin};
use sake_ole32_core::hstream::copy::{CopyTo, SetSize};
use sake_ole32_core::hstream::transfer::{Read, Write};

use super::needs;
use super::porter::Porter;

pub use sake_ole32_core::hstream::calls::{IID_ISEQUENTIAL_STREAM, IID_ISTREAM};
pub use sake_ole32_core::stat::status;

/// 流れの関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CreateStreamOnHGlobal", step(needs::streams, via Porter) Create),
    api!(Ole32, "GetHGlobalFromStream", pure(needs::streams) get_hglobal_from_stream),
];

/// IStream (objidl.h の宣言の順)。
pub static ISTREAM: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IStream",
    slots: &[
        Slot::Api(api!(Ole32, "IStream::QueryInterface", pure(needs::streams) query_interface)),
        Slot::Api(api!(Ole32, "IStream::AddRef", pure(needs::streams) add_ref)),
        Slot::Api(api!(Ole32, "IStream::Release", step(needs::streams, via Porter) Release)),
        Slot::Api(api!(Ole32, "IStream::Read", step(needs::streams, via Porter) Read)),
        Slot::Api(api!(Ole32, "IStream::Write", step(needs::streams, via Porter) Write)),
        Slot::Api(api!(Ole32, "IStream::Seek", pure(needs::streams) seek)),
        Slot::Api(api!(Ole32, "IStream::SetSize", step(needs::streams, via Porter) SetSize)),
        Slot::Api(api!(Ole32, "IStream::CopyTo", step(needs::streams, via Porter) CopyTo)),
        Slot::Api(api!(Ole32, "IStream::Commit", pure(needs::streams) commit)),
        Slot::Api(api!(Ole32, "IStream::Revert", pure(needs::streams) revert)),
        Slot::Api(api!(Ole32, "IStream::LockRegion", pure(needs::streams) region)),
        Slot::Api(api!(Ole32, "IStream::UnlockRegion", pure(needs::streams) region)),
        Slot::Api(api!(Ole32, "IStream::Stat", pure(needs::streams) stat)),
        Slot::Api(api!(Ole32, "IStream::Clone", step(needs::streams, via Porter) Twin)),
    ],
};
