//! ID3DXConstantTable の仮想関数の表と D3DXGetShaderConstantTable。処理は [`sake_d3dx9_core::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake::win::ole32::com::{Interface, Slot};
use sake_d3dx9_core::calls::*;

use super::D3dx9;

/// 仮想関数の並びは d3dx9shader.h の宣言の順。
pub(in crate::d3dx9) static ID3DXCONSTANTTABLE: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXConstantTable",
    slots: &[
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::QueryInterface", narrow pure(tables) query_constant_table)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::AddRef", narrow pure(tables) add_constant_table_ref)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::Release", narrow step(tables) ReleaseTable)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetBufferPointer", narrow pure(tables) constant_buffer_pointer)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetBufferSize", narrow pure(tables) constant_buffer_size)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetDesc", narrow pure(tables) constant_table_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantDesc", narrow pure(tables) constant_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetSamplerIndex", narrow pure(tables) constant_sampler_index)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstant", narrow pure(tables) constant_handle)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantByName", narrow pure(tables) constant_by_name)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantElement", narrow pure(tables) constant_element)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetDefaults", narrow step(tables) Set<SetDefaults>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetValue", narrow step(tables) Set<SetValue>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBool", narrow step(tables) Set<SetBool>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBoolArray", narrow step(tables) Set<SetBoolArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetInt", narrow step(tables) Set<SetInt>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetIntArray", narrow step(tables) Set<SetIntArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloat", narrow step(tables) Set<SetFloat>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloatArray", narrow step(tables) Set<SetFloatArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVector", narrow step(tables) Set<SetVector>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVectorArray", narrow step(tables) Set<SetVectorArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrix", narrow step(tables) Set<SetMatrix>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixArray", narrow step(tables) Set<SetMatrixArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixPointerArray", narrow step(tables) Set<SetMatrixPointerArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTranspose", narrow step(tables) Set<SetMatrixTranspose>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposeArray", narrow step(tables) Set<SetMatrixTransposeArray>)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposePointerArray", narrow step(tables) Set<SetMatrixTransposePointerArray>)),
    ],
};

pub(in crate::d3dx9) static APIS: [Api; 1] = [api!(D3dx9, "D3DXGetShaderConstantTable", narrow step(tables) GetTable)];

/// 定数の表の区画の表とゲストのメモリを貸す。
fn tables<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Tables<'a> {
    let (d3dx9, guest, _) = thread::with_memory(ctx);
    Tables { guest, tables: &mut d3dx9.constant_tables }
}
