//! ID3DXEffect の表の行と、ブロックの確保と装置の呼び出し。処理は [`sake_d3dx9_core::effect`] にある。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::win::Reply;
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
use sake_d3dx9_core::effect::operation::run::{Begin, BeginPass, CommitChanges, End as EndEffect, EndPass, OnLostDevice, OnResetDevice};
use sake_d3dx9_core::effect::operation::clone::CloneEffect;
use sake_d3dx9_core::effect::operation::manager::{GetStateManager, SetStateManager};
use sake_d3dx9_core::effect::operation::block::{ApplyParameterBlock, BeginParameterBlock, DeleteParameterBlock, EndParameterBlock};
use sake_d3dx9_core::effect::operation::parameters::{
    GetFunction, GetFunctionByName, GetFunctionDesc, GetPixelShader, GetPool, GetVertexShader, QueryInterface, SetArrayRange, SetRawValue,
};
use sake_d3dx9_core::effect::operation::objects::{GetCurrentTechnique, GetDevice, GetString, GetTexture, SetString, SetTechnique, SetTexture};
use sake_d3dx9_core::effect::operation::validate::{FindNextValidTechnique, IsParameterUsed, ValidateTechnique};
use sake_d3dx9_core::effect::operation::values::{
    Boolean, GetArray, GetMatrix, GetMatrixArray, GetMatrixPointerArray, GetScalar, GetValue, GetVector, GetVectorArray, Integer, ReadArray, Real, SetArray, SetBool, SetFloat,
    SetInt, SetMatrix, SetMatrixArray, SetMatrixPointerArray, SetValue, SetVector, SetVectorArray, Straight, Transposed,
};
use sake_d3dx9_core::effect::image::Blocks;
use sake_d3dx9_core::effect::operation::{AddRef, Copied, Kept, Create, Created, Release, Request, Screen, Scripted};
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
        Slot::Api(narrow!("ID3DXEffect::QueryInterface", Scripted<QueryInterface>)),
        Slot::Api(narrow!("ID3DXEffect::AddRef", Scripted<AddRef>)),
        Slot::Api(narrow!("ID3DXEffect::Release", Scripted<Release>)),
        Slot::Api(narrow!("ID3DXEffect::GetDesc", Scripted<GetDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterDesc", Scripted<GetParameterDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechniqueDesc", Scripted<GetTechniqueDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetPassDesc", Scripted<GetPassDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetFunctionDesc", Scripted<GetFunctionDesc>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameter", Scripted<GetParameter>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterByName", Scripted<GetParameterByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterBySemantic", Scripted<GetParameterBySemantic>)),
        Slot::Api(narrow!("ID3DXEffect::GetParameterElement", Scripted<GetParameterElement>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechnique", Scripted<GetTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::GetTechniqueByName", Scripted<GetTechniqueByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetPass", Scripted<GetPass>)),
        Slot::Api(narrow!("ID3DXEffect::GetPassByName", Scripted<GetPassByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetFunction", Scripted<GetFunction>)),
        Slot::Api(narrow!("ID3DXEffect::GetFunctionByName", Scripted<GetFunctionByName>)),
        Slot::Api(narrow!("ID3DXEffect::GetAnnotation", Scripted<GetAnnotation>)),
        Slot::Api(narrow!("ID3DXEffect::GetAnnotationByName", Scripted<GetAnnotationByName>)),
        Slot::Api(narrow!("ID3DXEffect::SetValue", Scripted<SetValue>)),
        Slot::Api(narrow!("ID3DXEffect::GetValue", Scripted<GetValue>)),
        Slot::Api(narrow!("ID3DXEffect::SetBool", Scripted<SetBool>)),
        Slot::Api(narrow!("ID3DXEffect::GetBool", Scripted<GetScalar<Boolean>>)),
        Slot::Api(narrow!("ID3DXEffect::SetBoolArray", Scripted<SetArray<Boolean>>)),
        Slot::Api(narrow!("ID3DXEffect::GetBoolArray", Scripted<ReadArray<GetArray<Boolean>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetInt", Scripted<SetInt>)),
        Slot::Api(narrow!("ID3DXEffect::GetInt", Scripted<GetScalar<Integer>>)),
        Slot::Api(narrow!("ID3DXEffect::SetIntArray", Scripted<SetArray<Integer>>)),
        Slot::Api(narrow!("ID3DXEffect::GetIntArray", Scripted<ReadArray<GetArray<Integer>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetFloat", Scripted<SetFloat>)),
        Slot::Api(narrow!("ID3DXEffect::GetFloat", Scripted<GetScalar<Real>>)),
        Slot::Api(narrow!("ID3DXEffect::SetFloatArray", Scripted<SetArray<Real>>)),
        Slot::Api(narrow!("ID3DXEffect::GetFloatArray", Scripted<ReadArray<GetArray<Real>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetVector", Scripted<SetVector>)),
        Slot::Api(narrow!("ID3DXEffect::GetVector", Scripted<GetVector>)),
        Slot::Api(narrow!("ID3DXEffect::SetVectorArray", Scripted<SetVectorArray>)),
        Slot::Api(narrow!("ID3DXEffect::GetVectorArray", Scripted<ReadArray<GetVectorArray>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrix", Scripted<SetMatrix<Straight>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrix", Scripted<GetMatrix<Straight>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrixArray", Scripted<SetMatrixArray<Straight>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrixArray", Scripted<ReadArray<GetMatrixArray<Straight>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrixPointerArray", Scripted<SetMatrixPointerArray<Straight>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrixPointerArray", Scripted<ReadArray<GetMatrixPointerArray<Straight>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrixTranspose", Scripted<SetMatrix<Transposed>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrixTranspose", Scripted<GetMatrix<Transposed>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrixTransposeArray", Scripted<SetMatrixArray<Transposed>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrixTransposeArray", Scripted<ReadArray<GetMatrixArray<Transposed>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetMatrixTransposePointerArray", Scripted<SetMatrixPointerArray<Transposed>>)),
        Slot::Api(narrow!("ID3DXEffect::GetMatrixTransposePointerArray", Scripted<ReadArray<GetMatrixPointerArray<Transposed>>>)),
        Slot::Api(narrow!("ID3DXEffect::SetString", Scripted<SetString>)),
        Slot::Api(narrow!("ID3DXEffect::GetString", Scripted<GetString>)),
        Slot::Api(narrow!("ID3DXEffect::SetTexture", Scripted<SetTexture>)),
        Slot::Api(narrow!("ID3DXEffect::GetTexture", Scripted<GetTexture>)),
        Slot::Api(narrow!("ID3DXEffect::GetPixelShader", Scripted<GetPixelShader>)),
        Slot::Api(narrow!("ID3DXEffect::GetVertexShader", Scripted<GetVertexShader>)),
        Slot::Api(narrow!("ID3DXEffect::SetArrayRange", Scripted<SetArrayRange>)),
        Slot::Api(narrow!("ID3DXEffect::GetPool", Scripted<GetPool>)),
        Slot::Api(narrow!("ID3DXEffect::SetTechnique", Scripted<SetTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::GetCurrentTechnique", Scripted<GetCurrentTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::ValidateTechnique", Scripted<ValidateTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::FindNextValidTechnique", Scripted<FindNextValidTechnique>)),
        Slot::Api(narrow!("ID3DXEffect::IsParameterUsed", Scripted<IsParameterUsed>)),
        Slot::Api(narrow!("ID3DXEffect::Begin", Scripted<Begin>)),
        Slot::Api(narrow!("ID3DXEffect::BeginPass", Scripted<BeginPass>)),
        Slot::Api(narrow!("ID3DXEffect::CommitChanges", Scripted<CommitChanges>)),
        Slot::Api(narrow!("ID3DXEffect::EndPass", Scripted<EndPass>)),
        Slot::Api(narrow!("ID3DXEffect::End", Scripted<EndEffect>)),
        Slot::Api(narrow!("ID3DXEffect::GetDevice", Scripted<GetDevice>)),
        Slot::Api(narrow!("ID3DXEffect::OnLostDevice", Scripted<OnLostDevice>)),
        Slot::Api(narrow!("ID3DXEffect::OnResetDevice", Scripted<OnResetDevice>)),
        Slot::Api(narrow!("ID3DXEffect::SetStateManager", Scripted<SetStateManager>)),
        Slot::Api(narrow!("ID3DXEffect::GetStateManager", Scripted<GetStateManager>)),
        Slot::Api(narrow!("ID3DXEffect::BeginParameterBlock", Scripted<BeginParameterBlock>)),
        Slot::Api(narrow!("ID3DXEffect::EndParameterBlock", Scripted<EndParameterBlock>)),
        Slot::Api(narrow!("ID3DXEffect::ApplyParameterBlock", Scripted<ApplyParameterBlock>)),
        Slot::Api(narrow!("ID3DXEffect::DeleteParameterBlock", Scripted<DeleteParameterBlock>)),
        Slot::Api(narrow!("ID3DXEffect::CloneEffect", CloneEffect)),
        Slot::Api(narrow!("ID3DXEffect::SetRawValue", Scripted<SetRawValue>)),
    ],
};

/// 実装している d3dx9 の関数。
pub(in crate::d3dx9) static APIS: [Api; 1] = [narrow!("D3DXCreateEffect", Create)];

/// 文字列の写しをゲストに置き、前の写しを返す。
fn kept(ctx: &mut Ctx<'_, '_, D3dx9>, Copied { effect, at, mut text }: Copied) -> Result<Option<Reply>, End> {
    text.push(0);
    let length = sake_num::len32(text.len()).ok_or(state("効果の文字列の長さ"))?;
    let address = ctx.heap_alloc(length)?.ok_or(End::Limit(Resource::BackingBytes))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(address), &text)? {
        return Ok(Some(reply));
    }
    let found = ctx.dll_mut().effects.each.get_mut(&effect).ok_or(state("写しを置く効果が無い"))?;
    if let Some(old) = found.keep_copy(Kept { at, address }) {
        ctx.heap_return(old, "ID3DXEffect の文字列の写し")?;
    }
    Ok(None)
}

/// 新しい効果のブロックを取り、オブジェクトを作って、最初の呼び出しをする。
fn placed<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>, created: Created) -> Result<Carried<Answered, N>, End> {
    let Created { mut effect, block, handles, inherited } = created;
    let full = End::Limit(Resource::BackingBytes);
    let length = sake_num::len32(block.len()).ok_or(state("効果の文字列の長さ"))?;
    let strings = ctx.heap_alloc(length)?.ok_or(full.clone())?;
    effect.place(Blocks { block: strings, handles: ctx.heap_alloc(handles.max(1))?.ok_or(full)? }, &inherited);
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
                for copy in gone.copies {
                    ctx.heap_return(copy, "ID3DXEffect の文字列の写し")?;
                }
                method
            }
            Request::Keep(copied) => {
                return Ok(match kept(ctx, copied)? {
                    Some(reply) => Carried::Later(reply),
                    None => Carried::Now(Answered { result: 0, contents: Vec::new() }, keep),
                });
            }
        };
        invoke(ctx, method, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        answered(arrived)
    }
}
