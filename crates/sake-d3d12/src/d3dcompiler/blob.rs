//! ID3DBlob の区画とヒープのブロックを作る・消すところ。表と方法は [`sake_d3d12_core::compiler::blob`] にある。
//!
//! d3dcompiler_47・d3d10・d3d12・d3dx9 (ID3DXBuffer) が同じオブジェクトを作るので、他の DLL は自分の needs.rs から [`put`] を呼ぶ。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep, halted};
use sake::win::state;
use sake_d3d12_core::compiler::blob::{Blob, EmptyBlob, FreeBlob, NewBlob};
use sake_d3d12_core::compiler::container;
use sake_shader::container::Container;
use sake_save::Save;

use super::{D3dcompiler, views, vtables};

/// その場で済む頼みに、後からの知らせが届いた。
const fn late<R>() -> Result<R, End> {
    Err(state("その場で済む d3dcompiler の頼みに、後からの知らせが届いた"))
}

/// `size` バイトの中身の、参照 1 の ID3DBlob を作り、番地と中身の先頭を返す。
///
/// # 契約
/// - 拒む: ヒープのブロックを取れなければ `None`。区画を取れなければ `Limit`
/// - 後: 新しい ID3DBlob の番地と、中身の先頭 (中身は書いていない) @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32) -> Result<Option<(u32, u32)>, End>)]
pub(crate) fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, size: u32) -> Result<Option<(u32, u32)>, End> {
    let Some(data) = ctx.heap_alloc(size)? else { return Ok(None) };
    let addr = ctx.com_object(&vtables::ID3DBLOB)?;
    ctx.dll_mut().blobs.adopt(addr, Blob { data, size });
    Ok(Some((addr, data)))
}

/// `bytes` を中身にした参照 1 の ID3DBlob を作り、番地を返す。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`
/// - 後: `bytes` を持つ新しい ID3DBlob の番地 @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &[u8]) -> Result<Result<u32, Reply>, End>)]
pub(crate) fn made(ctx: &mut Ctx<'_, '_, D3dcompiler>, bytes: &[u8]) -> Result<Result<u32, Reply>, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| End::Limit(Resource::BackingBytes))?;
    let (addr, data) = create(ctx, size)?.ok_or(End::Limit(Resource::BackingBytes))?;
    Ok(ctx.write_or_raise(Va::new(data), bytes)?.map(|()| addr))
}

/// `bytes` を中身にした参照 1 の ID3DBlob を作り、出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: 区画かヒープのブロックを取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: `bytes` を持つ新しい ID3DBlob のポインタを書いた @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests asmps10::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(crate) fn put(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    match made(ctx, bytes)? {
        Ok(addr) => ctx.write_or_raise(out, &addr.to_le_bytes()),
        Err(reply) => Ok(Err(reply)),
    }
}

impl Carry<D3dcompiler> for NewBlob {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(match made(ctx, &self.0)? {
            Ok(blob) => Carried::Now(blob, keep),
            Err(reply) => Carried::Later(reply),
        })
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        late()
    }
}

impl Carry<D3dcompiler> for EmptyBlob {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        Ok(Carried::Now(create(ctx, self.0)?.map(|(blob, _)| blob), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        late()
    }
}

impl Carry<D3dcompiler> for FreeBlob {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.heap_return(self.blob.data, "ID3DBlob の中身のブロック")?;
        ctx.free_com_object(self.address)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        late()
    }
}

/// 関数 `api` がゲストの `size` バイトの入れ物 `data` を [`container::open`] で読む。内側の失敗は、そのまま返す答え。
///
/// # 契約
/// - 後: 読めれば区画の並び、壊れた入れ物はその HRESULT の答え、読めない番地は access violation の答え @test(sake::guests d3dbox::the_default_host_matches_windows) @test(sake::guests d3dreflectbad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, Va, u32) -> Result<Result<Container, Reply>, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, data: Va, size: u32) -> Result<Result<Container, Reply>, End> {
    let read = container::open(&mut views::guest(ctx), data, size);
    match read {
        Ok(Ok(container)) => Ok(Ok(container)),
        Ok(Err(result)) => Ok(Err(Reply::Return(result))),
        Err(halt) => halted(api, ctx.at(), halt).map(Err),
    }
}
