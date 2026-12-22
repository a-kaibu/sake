//! ID3DXBuffer の仮想関数の表。並びは DirectX 9 SDK の d3dx9core.h の宣言の順。

use super::api::{add_ref, get_buffer_pointer, get_buffer_size, query_interface, release};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// ID3DXBuffer。
pub static ID3DXBUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3dx9,
    name: "ID3DXBuffer",
    slots: &[
        Slot::Api(api!(D3dx9, "ID3DXBuffer::QueryInterface", query_interface)),
        Slot::Api(api!(D3dx9, "ID3DXBuffer::AddRef", add_ref)),
        Slot::Api(api!(D3dx9, "ID3DXBuffer::Release", release)),
        Slot::Api(api!(D3dx9, "ID3DXBuffer::GetBufferPointer", get_buffer_pointer)),
        Slot::Api(api!(D3dx9, "ID3DXBuffer::GetBufferSize", get_buffer_size)),
    ],
};
