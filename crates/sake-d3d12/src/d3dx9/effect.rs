//! ID3DXEffect の表の行と、ブロックの確保と装置の呼び出し。処理は [`sake_d3dx9_core::effect`] にある。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3dx9_core::effect::operation::queries::{
    GetAnnotation, GetAnnotationByName, GetDesc, GetParameter, GetParameterByName, GetParameterBySemantic, GetParameterDesc, GetParameterElement, GetPass, GetPassByName,
    GetPassDesc, GetTechnique, GetTechniqueByName, GetTechniqueDesc,
};
use sake_d3dx9_core::effect::operation::{AddRef, Create, Created, Release, Request, Screen, Scripted};
use sake_d3dx9_core::effect::operation::script::{Popped, pop};
use sake_d3dx9_core::sprite::operation::Answered;
use sake_save::Save;

use super::D3dx9;
use super::sprite::{answered, invoke};

/// 借りる状態。
fn screen<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Screen<'a> {
    let process = ctx.process();
    let (d3dx9, _, env) = ctx.parts();
    Screen { effects: &mut d3dx9.effects, guest: Guest::new(env, process) }
}

/// 装置を呼ぶ番地と引数が 32 ビットなので、32 ビットのプログラムの関数。
macro_rules! narrow {
    ($name:literal, $operation:ty) => {
        Api { widths: Widths::Narrow, ..api!(D3dx9, $name, step(screen) $operation) }
    };
}

/// 仮想関数の並びは d3dx9effect.h の宣言の順。
pub(in crate::d3dx9) static ID3DXEFFECT: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXEffect",
    slots: &[
        Slot::Missing("ID3DXEffect::QueryInterface"),
        Slot::Api(narrow!("ID3DXEffect::AddRef", Scripted<AddRef>)),
        Slot::Api(narrow!("ID3DXEffect::Release", Scripted<Release>)),
        Slot::Api(narrow!("ID3DXEffect::GetDesc", Scripted<GetDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterDesc", Scripted<GetParameterDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechniqueDesc", Scripted<GetTechniqueDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetPassDesc", Scripted<GetPassDesc>)),
        Slot::Missing("ID3DXEffect::GetFunctionDesc"),
        Slot::Api(narrow!("ID3DXEffect::GetParameter", Scripted<GetParameter>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterByName", Scripted<GetParameterByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterBySemantic", Scripted<GetParameterBySemantic>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterElement", Scripted<GetParameterElement>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechnique", Scripted<GetTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechniqueByName", Scripted<GetTechniqueByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetPass", Scripted<GetPass>)),
        Slot::Api(narrow!("ID3DXEffect::GetPassByName", Scripted<GetPassByName>)),
        Slot::Missing("ID3DXEffect::GetFunction"),
        Slot::Missing("ID3DXEffect::GetFunctionByName"),
        Slot::Api(narrow!("ID3DXEffect::GetAnnotation", Scripted<GetAnnotation>)),
        Slot::Api(narrow!("ID3DXEffect::GetAnnotationByName", Scripted<GetAnnotationByName>)),
        Slot::Missing("ID3DXEffect::SetValue"),
        Slot::Missing("ID3DXEffect::GetValue"),
        Slot::Missing("ID3DXEffect::SetBool"),
        Slot::Missing("ID3DXEffect::GetBool"),
        Slot::Missing("ID3DXEffect::SetBoolArray"),
        Slot::Missing("ID3DXEffect::GetBoolArray"),
        Slot::Missing("ID3DXEffect::SetInt"),
        Slot::Missing("ID3DXEffect::GetInt"),
        Slot::Missing("ID3DXEffect::SetIntArray"),
        Slot::Missing("ID3DXEffect::GetIntArray"),
        Slot::Missing("ID3DXEffect::SetFloat"),
        Slot::Missing("ID3DXEffect::GetFloat"),
        Slot::Missing("ID3DXEffect::SetFloatArray"),
        Slot::Missing("ID3DXEffect::GetFloatArray"),
        Slot::Missing("ID3DXEffect::SetVector"),
        Slot::Missing("ID3DXEffect::GetVector"),
        Slot::Missing("ID3DXEffect::SetVectorArray"),
        Slot::Missing("ID3DXEffect::GetVectorArray"),
        Slot::Missing("ID3DXEffect::SetMatrix"),
        Slot::Missing("ID3DXEffect::GetMatrix"),
        Slot::Missing("ID3DXEffect::SetMatrixArray"),
        Slot::Missing("ID3DXEffect::GetMatrixArray"),
        Slot::Missing("ID3DXEffect::SetMatrixPointerArray"),
        Slot::Missing("ID3DXEffect::GetMatrixPointerArray"),
        Slot::Missing("ID3DXEffect::SetMatrixTranspose"),
        Slot::Missing("ID3DXEffect::GetMatrixTranspose"),
        Slot::Missing("ID3DXEffect::SetMatrixTransposeArray"),
        Slot::Missing("ID3DXEffect::GetMatrixTransposeArray"),
        Slot::Missing("ID3DXEffect::SetMatrixTransposePointerArray"),
        Slot::Missing("ID3DXEffect::GetMatrixTransposePointerArray"),
        Slot::Missing("ID3DXEffect::SetString"),
        Slot::Missing("ID3DXEffect::GetString"),
        Slot::Missing("ID3DXEffect::SetTexture"),
        Slot::Missing("ID3DXEffect::GetTexture"),
        Slot::Missing("ID3DXEffect::GetPixelShader"),
        Slot::Missing("ID3DXEffect::GetVertexShader"),
        Slot::Missing("ID3DXEffect::SetArrayRange"),
        Slot::Missing("ID3DXEffect::GetPool"),
        Slot::Missing("ID3DXEffect::SetTechnique"),
        Slot::Missing("ID3DXEffect::GetCurrentTechnique"),
        Slot::Missing("ID3DXEffect::ValidateTechnique"),
        Slot::Missing("ID3DXEffect::FindNextValidTechnique"),
        Slot::Missing("ID3DXEffect::IsParameterUsed"),
        Slot::Missing("ID3DXEffect::Begin"),
        Slot::Missing("ID3DXEffect::BeginPass"),
        Slot::Missing("ID3DXEffect::CommitChanges"),
        Slot::Missing("ID3DXEffect::EndPass"),
        Slot::Missing("ID3DXEffect::End"),
        Slot::Missing("ID3DXEffect::GetDevice"),
        Slot::Missing("ID3DXEffect::OnLostDevice"),
        Slot::Missing("ID3DXEffect::OnResetDevice"),
        Slot::Missing("ID3DXEffect::SetStateManager"),
        Slot::Missing("ID3DXEffect::GetStateManager"),
        Slot::Missing("ID3DXEffect::BeginParameterBlock"),
        Slot::Missing("ID3DXEffect::EndParameterBlock"),
        Slot::Missing("ID3DXEffect::ApplyParameterBlock"),
        Slot::Missing("ID3DXEffect::DeleteParameterBlock"),
        Slot::Missing("ID3DXEffect::CloneEffect"),
        Slot::Missing("ID3DXEffect::SetRawValue"),
    ],
};

/// 実装している d3dx9 の関数。
pub(in crate::d3dx9) static APIS: [Api; 1] = [narrow!("D3DXCreateEffect", Create)];

/// 新しい効果のブロックを取り、オブジェクトを作って、最初の呼び出しをする。
fn placed<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>, created: Created) -> Result<Carried<Answered, N>, End> {
    let Created { mut effect, block, handles } = created;
    let full = End::Limit(Resource::BackingBytes);
    let length = sake_num::len32(block.len()).ok_or(state("効果の文字列の長さ"))?;
    effect.block = ctx.heap_alloc(length)?.ok_or(full.clone())?;
    effect.handles = ctx.heap_alloc(handles.max(1))?.ok_or(full)?;
    if let Err(reply) = ctx.write_or_raise(Va::new(effect.block), &block)? {
        return Ok(Carried::Later(reply));
    }
    let object = ctx.com_object(&ID3DXEFFECT)?;
    let effects = &mut ctx.dll_mut().effects;
    effects.adopt(sake::win::args::ComObject(object), effect);
    let Popped { method, .. } = pop(effects, object).ok_or(state("作ったばかりの効果に呼ぶものが無い"))?;
    invoke(ctx, method, keep.then()).map(Carried::Later)
}

impl Carry<D3dx9> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<Answered, N>, End> {
        let method = match self {
            Request::Create(created) => return placed(ctx, keep, *created),
            Request::Call(method) => method,
            Request::Last(method, gone) => {
                ctx.heap_return(gone.block, "ID3DXEffect の文字列のブロック")?;
                ctx.heap_return(gone.handles, "ID3DXEffect のハンドルのブロック")?;
                method
            }
        };
        invoke(ctx, method, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        answered(arrived)
    }
}
