//! d3dcompiler_47 の関数の表のうち、シェーダーの入れ物を扱う行。処理の関数は [`sake_d3d12_core::compiler::parts`] にある。

use sake::end::End;
use sake::win::ole32::com::S_OK;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_d3d12_core::compiler::parts::{BothSignatures, CreateBlob, DebugInfo, GetBlobPart, GetPart, InputSignature, OutputSignature, SetBlobPart, StripShader};

pub(super) use sake_d3d12_core::compiler::INVALID_CALL;

use super::views::guest;
use super::{D3dcompiler, blob};

/// E_FAIL。
pub(super) const E_FAIL: u32 = 0x8000_4005;

/// `out` へ `bytes` の ID3DBlob を書き、S_OK を答える。
///
/// # 契約
/// - 拒む: ID3DBlob を作れなければ `End`
/// - 後: 書ければ S_OK、書けなければ access violation の答え @test(sake::guests asmps10::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u8]) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, bytes: &[u8]) -> Result<Reply, End> {
    Ok(match blob::put(ctx, out, bytes)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// 実装している d3dcompiler_47 の関数。
pub static APIS: [Api; 8] = [
    api!(D3dcompiler, "D3DCreateBlob", narrow step(guest) CreateBlob),
    api!(D3dcompiler, "D3DGetBlobPart", narrow step(guest) GetBlobPart),
    api!(D3dcompiler, "D3DGetDebugInfo", narrow step(guest) GetPart<DebugInfo>),
    api!(D3dcompiler, "D3DGetInputAndOutputSignatureBlob", narrow step(guest) GetPart<BothSignatures>),
    api!(D3dcompiler, "D3DGetInputSignatureBlob", narrow step(guest) GetPart<InputSignature>),
    api!(D3dcompiler, "D3DGetOutputSignatureBlob", narrow step(guest) GetPart<OutputSignature>),
    api!(D3dcompiler, "D3DSetBlobPart", narrow step(guest) SetBlobPart),
    api!(D3dcompiler, "D3DStripShader", narrow step(guest) StripShader),
];
