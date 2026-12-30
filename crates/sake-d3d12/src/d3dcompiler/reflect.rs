//! 反映のオブジェクトと入れ物の写しのブロックを作る・消すところ。表と方法は [`sake_d3d12_core::compiler::reflect`] にある。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d12_core::compiler::reflect::objects::{Nothing, Owned};
use sake_d3d12_core::compiler::reflect::{FreeReflection, Made, MakeNothing, NewReflection, Reflect};
use sake_save::Save;

use super::views::reflecting;
use super::{D3dcompiler, vtables};

/// 反映の関数。
pub static APIS: [Api; 1] = [api!(D3dcompiler, "D3DReflect", narrow step(reflecting) Reflect)];

/// 語 `words` を `out` へ書いて S_OK を返す (d3dx9 の定数の表の答えにも使う)。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: 小さい桁からの語と S_OK。書けなければ access violation の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u32]) -> Result<Reply, End>)]
pub(crate) fn describe(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Ok(match ctx.write_or_raise(out, &bytes)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// その場で済む頼みに、後からの知らせが届いた。
const fn late<R>() -> Result<R, End> {
    Err(state("その場で済む d3dcompiler の頼みに、後からの知らせが届いた"))
}

impl Carry<D3dcompiler> for NewReflection {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<Made, N>, End> {
        let size = u32::try_from(self.bytes.len()).map_err(|_| End::Limit(Resource::BackingBytes))?;
        let block = ctx.heap_alloc(size)?.ok_or(End::Limit(Resource::BackingBytes))?;
        if let Err(reply) = ctx.write_or_raise(Va::new(block), &self.bytes)? {
            return Ok(Carried::Later(reply));
        }
        let this = ctx.com_object(&vtables::ID3D11SHADERREFLECTION)?;
        let mut owned = Owned::default();
        for _ in 0..self.buffers {
            owned.buffers.push(ctx.com_object(&vtables::ID3D11SHADERREFLECTIONCONSTANTBUFFER)?);
        }
        for _ in 0..self.variables {
            owned.variables.push(ctx.com_object(&vtables::ID3D11SHADERREFLECTIONVARIABLE)?);
        }
        for _ in 0..self.types {
            owned.types.push(ctx.com_object(&vtables::ID3D11SHADERREFLECTIONTYPE)?);
        }
        Ok(Carried::Now(Made { this, block, owned }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Made, End> {
        late()
    }
}

impl Carry<D3dcompiler> for FreeReflection {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        for address in self.owned.all() {
            ctx.free_com_object(address)?;
        }
        ctx.heap_return(self.block, "ID3DBlob の中身のブロック")?;
        ctx.free_com_object(self.this)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        late()
    }
}

impl Carry<D3dcompiler> for MakeNothing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<Nothing, N>, End> {
        const LABEL: &[u8; 9] = b"$Invalid\0";
        let label = ctx.heap_alloc(9)?.ok_or(End::Limit(Resource::BackingBytes))?;
        if ctx.write_or_raise(Va::new(label), LABEL)?.is_err() {
            return Err(state("取ったばかりのブロックに書けない"));
        }
        let buffer = ctx.com_object(&vtables::ID3D11SHADERREFLECTIONCONSTANTBUFFER)?;
        let variable = ctx.com_object(&vtables::ID3D11SHADERREFLECTIONVARIABLE)?;
        let kind = ctx.com_object(&vtables::ID3D11SHADERREFLECTIONTYPE)?;
        Ok(Carried::Now(Nothing { buffer, variable, kind, label }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Nothing, End> {
        late()
    }
}
