//! ID3DBlob と反映の仮想関数の表。並びは Windows SDK の d3dcommon.h・d3d11shader.h の宣言の順。

use sake_d3d12_core::compiler::blob::{Release, add_ref, get_buffer_pointer, get_buffer_size, query_interface};
use super::views::{blobs, calls};
use super::views::{reflecting, reflections};
use sake_d3d12_core::compiler::reflect::buffers::{self, VariableBuffer, VariableByIndex, VariableType};
use sake_d3d12_core::compiler::reflect::objects::Get;
use sake_d3d12_core::compiler::reflect::queries::{
    self, ConstantBufferByIndex, ConstantBufferByName, VariableByName, get_bitwise_instruction_count, get_conversion_instruction_count,
    get_gs_input_primitive, get_input_parameter_desc, get_min_feature_level, get_mov_instruction_count, get_movc_instruction_count,
    get_num_interface_slots, get_output_parameter_desc, get_patch_constant_parameter_desc, get_requires_flags, get_resource_binding_desc,
    get_resource_binding_desc_by_name, get_thread_group_size, is_sample_frequency_shader,
};
use sake_d3d12_core::compiler::reflect::types::{self, InterfaceByIndex, MemberByIndex, MemberByName, MemberName};
use sake_d3d12_core::compiler::reflect::{self, Release as ReflectionRelease, add_ref as reflection_add_ref};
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
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::QueryInterface", narrow pure(reflecting) reflect::query_interface)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::AddRef", narrow pure(reflections) reflection_add_ref)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::Release", narrow step(reflections) ReflectionRelease)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetDesc", narrow pure(reflecting) queries::get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByIndex", narrow step(reflecting) Get<ConstantBufferByIndex>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConstantBufferByName", narrow step(reflecting) Get<ConstantBufferByName>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDesc", narrow pure(reflecting) get_resource_binding_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetInputParameterDesc", narrow pure(reflecting) get_input_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetOutputParameterDesc", narrow pure(reflecting) get_output_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetPatchConstantParameterDesc", narrow pure(reflecting) get_patch_constant_parameter_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetVariableByName", narrow step(reflecting) Get<VariableByName>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetResourceBindingDescByName", narrow pure(reflecting) get_resource_binding_desc_by_name)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovInstructionCount", narrow pure(reflections) get_mov_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMovcInstructionCount", narrow pure(reflections) get_movc_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetConversionInstructionCount", narrow pure(reflections) get_conversion_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetBitwiseInstructionCount", narrow pure(reflections) get_bitwise_instruction_count)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetGSInputPrimitive", narrow pure(reflections) get_gs_input_primitive)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::IsSampleFrequencyShader", narrow pure(reflections) is_sample_frequency_shader)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetNumInterfaceSlots", narrow pure(reflections) get_num_interface_slots)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetMinFeatureLevel", narrow pure(reflecting) get_min_feature_level)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetThreadGroupSize", narrow pure(reflecting) get_thread_group_size)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflection::GetRequiresFlags", narrow pure(reflections) get_requires_flags)),
    ],
};

/// 反映の中の定数バッファ (IUnknown の方法は無い)。
pub static ID3D11SHADERREFLECTIONCONSTANTBUFFER: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionConstantBuffer",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetDesc", narrow pure(reflecting) buffers::get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex", narrow step(reflecting) Get<VariableByIndex>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionConstantBuffer::GetVariableByName", narrow step(reflecting) Get<buffers::VariableByName>)),
    ],
};

/// 反映の中の変数。
pub static ID3D11SHADERREFLECTIONVARIABLE: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionVariable",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetDesc", narrow pure(reflecting) buffers::variable_get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetType", narrow step(reflecting) Get<VariableType>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetBuffer", narrow step(reflecting) Get<VariableBuffer>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionVariable::GetInterfaceSlot", narrow pure(reflections) buffers::variable_get_interface_slot)),
    ],
};

/// 反映の中の型。
pub static ID3D11SHADERREFLECTIONTYPE: Interface = Interface {
    module: sake::win::api::Dll::D3dcompiler,
    name: "ID3D11ShaderReflectionType",
    slots: &[
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetDesc", narrow pure(reflecting) types::get_desc)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByIndex", narrow step(reflecting) Get<MemberByIndex>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeByName", narrow step(reflecting) Get<MemberByName>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetMemberTypeName", narrow step(reflecting) Get<MemberName>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsEqual", narrow pure(reflecting) types::is_equal)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetSubType", narrow pure(reflections) types::get_sub_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetBaseClass", narrow pure(reflections) types::get_base_class)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetNumInterfaces", narrow pure(reflections) types::get_num_interfaces)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::GetInterfaceByIndex", narrow step(reflecting) Get<InterfaceByIndex>)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::IsOfType", narrow pure(reflecting) types::is_of_type)),
        Slot::Api(api!(D3dcompiler, "ID3D11ShaderReflectionType::ImplementsInterface", narrow pure(reflecting) types::implements_interface)),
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
