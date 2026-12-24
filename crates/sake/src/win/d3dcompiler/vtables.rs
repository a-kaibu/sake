//! ID3DBlob と反映の仮想関数の表。並びは Windows SDK の d3dcommon.h・d3d11shader.h の宣言の順。

use super::blob::{add_ref, get_buffer_pointer, get_buffer_size, query_interface, release};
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
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// ID3DBlob (ID3D10Blob と ID3DXBuffer も同じ IID と同じ並び)。
pub static ID3DBLOB: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3DBlob",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3DBlob::QueryInterface", typed query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::AddRef", typed add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::Release", typed release)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferPointer", typed get_buffer_pointer)),
        Slot::Api(api!(D3dcompiler, "ID3DBlob::GetBufferSize", typed get_buffer_size)),
    ],
};

/// 反映 (ID3D12ShaderReflection も同じ並び)。
pub static ID3D11SHADERREFLECTION: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflection",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::QueryInterface", typed reflection_query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::AddRef", typed reflection_add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::Release", typed reflection_release)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetDesc", typed get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByIndex", typed get_constant_buffer_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByName", typed get_constant_buffer_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDesc", typed get_resource_binding_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetInputParameterDesc", typed get_input_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetOutputParameterDesc", typed get_output_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetPatchConstantParameterDesc", typed get_patch_constant_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetVariableByName", typed get_variable_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDescByName", typed get_resource_binding_desc_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovInstructionCount", typed get_mov_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovcInstructionCount", typed get_movc_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConversionInstructionCount", typed get_conversion_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetBitwiseInstructionCount", typed get_bitwise_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetGSInputPrimitive", typed get_gs_input_primitive)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::IsSampleFrequencyShader", typed is_sample_frequency_shader)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetNumInterfaceSlots", typed get_num_interface_slots)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMinFeatureLevel", typed get_min_feature_level)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetThreadGroupSize", typed get_thread_group_size)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetRequiresFlags", typed get_requires_flags)),
    ],
};

/// 反映の中の定数バッファ (IUnknown の方法は無い)。
pub static ID3D11SHADERREFLECTIONCONSTANTBUFFER: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionConstantBuffer",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetDesc", typed buffer_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex", typed buffer_get_variable_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByName", typed buffer_get_variable_by_name)),
    ],
};

/// 反映の中の変数。
pub static ID3D11SHADERREFLECTIONVARIABLE: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionVariable",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetDesc", typed variable_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetType", typed variable_get_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetBuffer", typed variable_get_buffer)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetInterfaceSlot", typed variable_get_interface_slot)),
    ],
};

/// 反映の中の型。
pub static ID3D11SHADERREFLECTIONTYPE: Interface = Interface {
    module: crate::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionType",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetDesc", typed type_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByIndex", typed type_get_member_type_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByName", typed type_get_member_type_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeName", typed type_get_member_type_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsEqual", typed type_is_equal)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetSubType", typed type_get_sub_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetBaseClass", typed type_get_base_class)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetNumInterfaces", typed type_get_num_interfaces)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetInterfaceByIndex", typed type_get_interface_by_index)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsOfType", typed type_is_of_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::ImplementsInterface", typed type_implements_interface)),
    ],
};
