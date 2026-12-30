//! ID3DBlob と反映の仮想関数の表。並びは Windows SDK の d3dcommon.h・d3d11shader.h の宣言の順。

use sake_d3d12_core::compiler::blob::{Release, add_ref, get_buffer_pointer, get_buffer_size, query_interface};
use super::views::{blobs, calls};
use super::pieces::{
    buffer_get_desc, buffer_get_variable_by_index, buffer_get_variable_by_name, type_get_base_class, type_get_desc, type_get_interface_by_index,
    type_get_member_type_by_index, type_get_member_type_by_name, type_get_member_type_name, type_get_num_interfaces, type_get_sub_type,
    type_implements_interface, type_is_equal, type_is_of_type, variable_get_buffer, variable_get_desc, variable_get_interface_slot, variable_get_type,
};
use super::reflect::{
    get_bitwise_instruction_count, get_constant_buffer_by_index, get_constant_buffer_by_name, get_conversion_instruction_count, get_desc,
    get_gs_input_primitive, get_input_parameter_desc, get_min_feature_level, get_mov_instruction_count, get_movc_instruction_count,
    get_num_interface_slots, get_output_parameter_desc, get_patch_constant_parameter_desc, get_requires_flags, get_resource_binding_desc,
    get_resource_binding_desc_by_name, get_thread_group_size, get_variable_by_name, is_sample_frequency_shader, reflection_add_ref,
    reflection_query_interface, reflection_release,
};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// ID3DBlob (ID3D10Blob と ID3DXBuffer も同じ IID と同じ並び)。
pub static ID3DBLOB: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3DBlob",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3DBlob::QueryInterface", narrow pure(calls) query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::AddRef", narrow pure(blobs) add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::Release", narrow step(blobs) Release)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferPointer", narrow pure(blobs) get_buffer_pointer)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferSize", narrow pure(blobs) get_buffer_size)),
    ],
};

/// 反映 (ID3D12ShaderReflection も同じ並び)。
pub static ID3D11SHADERREFLECTION: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflection",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::QueryInterface", reflection_query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::AddRef", reflection_add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::Release", reflection_release)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetDesc", get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByIndex", get_constant_buffer_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByName", get_constant_buffer_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDesc", get_resource_binding_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetInputParameterDesc", get_input_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetOutputParameterDesc", get_output_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetPatchConstantParameterDesc", get_patch_constant_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetVariableByName", get_variable_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDescByName", get_resource_binding_desc_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovInstructionCount", get_mov_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovcInstructionCount", get_movc_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConversionInstructionCount", get_conversion_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetBitwiseInstructionCount", get_bitwise_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetGSInputPrimitive", get_gs_input_primitive)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::IsSampleFrequencyShader", is_sample_frequency_shader)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetNumInterfaceSlots", get_num_interface_slots)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMinFeatureLevel", get_min_feature_level)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetThreadGroupSize", get_thread_group_size)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetRequiresFlags", get_requires_flags)),
    ],
};

/// 反映の中の定数バッファ (IUnknown の方法は無い)。
pub static ID3D11SHADERREFLECTIONCONSTANTBUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionConstantBuffer",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetDesc", buffer_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex", buffer_get_variable_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByName", buffer_get_variable_by_name)),
    ],
};

/// 反映の中の変数。
pub static ID3D11SHADERREFLECTIONVARIABLE: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionVariable",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetDesc", variable_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetType", variable_get_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetBuffer", variable_get_buffer)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetInterfaceSlot", variable_get_interface_slot)),
    ],
};

/// 反映の中の型。
pub static ID3D11SHADERREFLECTIONTYPE: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionType",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetDesc", type_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByIndex", type_get_member_type_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByName", type_get_member_type_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeName", type_get_member_type_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsEqual", type_is_equal)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetSubType", type_get_sub_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetBaseClass", type_get_base_class)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetNumInterfaces", type_get_num_interfaces)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetInterfaceByIndex", type_get_interface_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsOfType", type_is_of_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::ImplementsInterface", type_implements_interface)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 5] = [
    &ID3DBLOB,
    &ID3D11SHADERREFLECTION,
    &ID3D11SHADERREFLECTIONCONSTANTBUFFER,
    &ID3D11SHADERREFLECTIONVARIABLE,
    &ID3D11SHADERREFLECTIONTYPE,
];
