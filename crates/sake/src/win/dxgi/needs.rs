//! dxgi と d3d11 が他の DLL とプロセス全体に頼むこと。自分の状態 ([`super::Dxgi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Resource;

use crate::end::End;
use crate::guest::{PAGE, Va, align_up};
use crate::win::abi::{self, Guest};
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::vm::Origin;
use crate::win::state;

use super::Dxgi;

/// 写像できる資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保の途中で止まれば `End`。場所か資源が無ければ `Ok(None)`
/// - 後: 確保した領域の先頭 (ページの先頭なので 16 の倍数) @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, u32) -> Result<Option<Va>, End>)]
pub(in crate::win) fn allocate_surface(ctx: &mut Ctx<'_, '_, Dxgi>, len: u32) -> Result<Option<Va>, End> {
    let Some(reserved) = align_up(len, PAGE) else {
        return Ok(None);
    };
    let (win, env) = ctx.whole();
    match win.allocate(env, reserved, Origin::Surface)? {
        Ok(base) => Ok(Some(base)),
        Err(Resource::Mappings | Resource::BackingBytes) => Ok(None),
        Err(other) => Err(End::Limit(other)),
    }
}

/// [`allocate_surface`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_surface`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(in crate::win) fn release_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 写像できる資源の領域 `base` の `offset` から `len` バイト (ゲストが領域の保護を変えていれば読めない)。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 領域のバイト列 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Va, u32, u32) -> Result<Vec<u8>, End>)]
pub(in crate::win) fn read_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    let addr = base.get().checked_add(offset).ok_or(state("資源の中身の位置"))?;
    let len = usize::try_from(len).map_err(|_| state("資源の中身の長さ"))?;
    abi::read_vec(ctx.process(), ctx.env(), Va::new(addr), len).or_unsupported("ID3D11DeviceContext", D3d11Case::BadPointer)
}

/// 写像できる資源の領域 `base` の `offset` から `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 領域の `offset` からが `bytes` @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Va, u32, &[u8]) -> Result<(), End>)]
pub(in crate::win) fn write_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va, offset: u32, bytes: &[u8]) -> Result<(), End> {
    let addr = base.get().checked_add(offset).ok_or(state("資源の中身の位置"))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_unsupported("ID3D11DeviceContext", D3d11Case::BadPointer)
}
