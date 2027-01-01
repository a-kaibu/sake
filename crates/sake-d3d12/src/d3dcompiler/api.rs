//! d3dcompiler_47 の関数の表のうち、シェーダーの入れ物を扱う行。処理の関数は [`sake_d3d12_core::compiler::parts`] にある。

use sake::win::api::{Api, api};
use sake_d3d12_core::compiler::parts::{BothSignatures, CreateBlob, DebugInfo, GetBlobPart, GetPart, InputSignature, OutputSignature, SetBlobPart, StripShader};

use super::views::guest;

/// 実装している d3dcompiler_47 の関数。
pub static APIS: [Api; 8] = [
    api!(D3dcompiler, "D3DCreateBlob", step(guest) CreateBlob),
    api!(D3dcompiler, "D3DGetBlobPart", step(guest) GetBlobPart),
    api!(D3dcompiler, "D3DGetDebugInfo", step(guest) GetPart<DebugInfo>),
    api!(D3dcompiler, "D3DGetInputAndOutputSignatureBlob", step(guest) GetPart<BothSignatures>),
    api!(D3dcompiler, "D3DGetInputSignatureBlob", step(guest) GetPart<InputSignature>),
    api!(D3dcompiler, "D3DGetOutputSignatureBlob", step(guest) GetPart<OutputSignature>),
    api!(D3dcompiler, "D3DSetBlobPart", step(guest) SetBlobPart),
    api!(D3dcompiler, "D3DStripShader", step(guest) StripShader),
];
