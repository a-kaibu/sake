//! ID3DBlob の仮想関数の表。並びは Windows SDK の d3dcommon.h の宣言の順。

use super::blob::{add_ref, get_buffer_pointer, get_buffer_size, query_interface, release};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// ID3DBlob (ID3D10Blob と ID3DXBuffer も同じ IID と同じ並び)。
pub static ID3DBLOB: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3DBlob",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3DBlob::QueryInterface", query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::AddRef", add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::Release", release)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferPointer", get_buffer_pointer)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferSize", get_buffer_size)),
    ],
};
