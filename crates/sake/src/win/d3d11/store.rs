//! 資源の中身の置き方: 段と枚ごとの位置と歩幅、読み書き。
//!
//! 実機 (guest/d3d11swap.golden・guest/d3d11use.golden): 行の歩幅は 4 の倍数、面の歩幅は枚が二つ以上なら 16 の倍数、
//! 段はどれも 16 の倍数の位置から始まり、一つの段の全ての枚が続いて並ぶ。

use super::unit::Unit;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::needs;
use crate::win::dxgi::object::Id;
use crate::win::shading::contents::Contents;

/// 一つの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Level {
    /// 最初の枚の先頭。
    pub(in crate::win) offset: u32,
    /// 行の歩幅。
    pub(in crate::win) row: u32,
    /// 面 (枚と奥行き) の歩幅。
    pub(in crate::win) slice: u32,
    /// 幅・高さ・奥行き (画素)。
    pub(in crate::win) size: [u32; 3],
}

/// 資源の中身のある所。
#[derive(Debug)]
pub(in crate::win) enum Memory {
    /// ゲストから見えない資源。
    Host(Contents),
    /// 写像できる資源 (ゲストのメモリの領域)。
    Guest(Va),
}

/// `value` を `step` の倍数に切り上げる。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `value` 以上の最小の倍数 @kani(d3d11_layout_rounds)
///
/// 篩型で絞らない: 値はどの値でも (割って掛けるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn round(value: u32, step: u32) -> Option<u32> {
    value.checked_next_multiple_of(step)
}

/// 段 `level` の寸法 (どの辺も 1 より小さくならない)。
///
/// # 契約
/// - 後: 各辺を 2 で `level` 度割った値と 1 の大きい方 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と段はどの値でも (右へずらすだけ)
#[flux_rs::spec(fn([u32; _], u32) -> [u32; _])]
pub(in crate::win) fn shrunk(size: [u32; 3], level: u32) -> [u32; 3] {
    let [width, height, depth] = size;
    let half = |edge: u32| edge.checked_shr(level).unwrap_or(0).max(1);
    [half(width), half(height), half(depth)]
}

/// 寸法 `size`・`mips` 段・`array` 枚の資源の、段の並びと全体のバイト数。
///
/// # 契約
/// - 拒む: 全体が 32 ビットに収まらなければ `None`
/// - 後: 行の歩幅は 4 の倍数、枚が二つ以上なら面の歩幅は 16 の倍数、段の先頭は 16 の倍数 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と数はどの値でも (あふれは拒む)
#[flux_rs::spec(fn(Unit, [u32; _], u32, u32) -> Option<(Vec<Level>, u32)>)]
pub(in crate::win) fn layout(unit: Unit, size: [u32; 3], mips: u32, array: u32) -> Option<(Vec<Level>, u32)> {
    let mut levels = Vec::new();
    let mut offset = 0u32;
    for level in 0..mips {
        let edges = shrunk(size, level);
        let [width, height, depth] = edges;
        let row = round(unit.across(width).checked_mul(unit.bytes)?, 4)?;
        let plane = row.checked_mul(unit.down(height))?;
        let slice = if array > 1 { round(plane, 16)? } else { plane };
        levels.push(Level { offset, row, slice, size: edges });
        let planes = depth.checked_mul(array)?;
        offset = round(offset.checked_add(slice.checked_mul(planes)?)?, 16)?;
    }
    Some((levels, offset))
}

/// 資源 `id` の中身の `offset` から `len` バイト。
///
/// # 契約
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 中身のバイト列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (中身の外は拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32) -> Result<Vec<u8>, End>)]
pub(in crate::win) fn read(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    // 塗った中身は資源が持ち続けるので、続けて読んでも塗るのは一度。
    let base = match &mut ctx.dll_mut().resource_mut(id)?.memory {
        Memory::Host(contents) => {
            contents.settle();
            return cut(&contents.bytes(), offset, len).map(<[u8]>::to_vec).ok_or(outside());
        }
        Memory::Guest(base) => *base,
    };
    needs::read_surface(ctx, base, offset, len)
}

/// 資源 `id` の中身の `offset` から `bytes` を書く。
///
/// # 契約
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 中身の `offset` からが `bytes`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリへ書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (中身の外は拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, &[u8]) -> Result<(), End>)]
pub(in crate::win) fn write(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, offset: u32, bytes: &[u8]) -> Result<(), End> {
    let base = match &mut ctx.dll_mut().resource_mut(id)?.memory {
        Memory::Host(contents) => {
            return contents.change(|all| {
                let place = usize::try_from(offset).ok().and_then(|start| all.get_mut(start..start.checked_add(bytes.len())?));
                place.ok_or(outside())?.copy_from_slice(bytes);
                Ok(())
            });
        }
        Memory::Guest(base) => *base,
    };
    needs::write_surface(ctx, base, offset, bytes)
}

/// 資源 `id` の全体の、今の中身。
///
/// # 契約
/// - 拒む: 資源でなければ内部の不変条件の違反
/// - 後: 後で資源が変わっても変わらない中身
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id) -> Result<Contents, End>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id) -> Result<Contents, End> {
    let resource = ctx.dll().resource_of(id)?;
    let (base, len) = match &resource.memory {
        Memory::Host(contents) => return Ok(contents.clone()),
        Memory::Guest(base) => (*base, super::create::total(resource).ok_or(outside())?),
    };
    needs::read_surface(ctx, base, 0, len).map(Contents::of)
}

/// 資源 `id` の中身を `new` にする。
///
/// # 契約
/// - 拒む: 中身をホストが持つ資源でなければ内部の不変条件の違反
/// - 後: 中身は `new`
/// - 変える: dxgi
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Dxgi, Id, Contents) -> Result<(), End>)]
pub(super) fn replace(dxgi: &mut Dxgi, id: Id, new: Contents) -> Result<(), End> {
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(outside()) };
    *old = new;
    Ok(())
}

/// 中身の外を触った。
///
/// # 契約
/// - 後: 内部の不変条件の違反
const fn outside() -> End {
    crate::win::state("資源の中身の外を触った")
}

/// `bytes` の `offset` から `len` バイト。
///
/// # 契約
/// - 拒む: 外なら `None`
/// - 後: その範囲
///
/// 篩型で絞らない: 位置はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], u32, u32) -> Option<&[u8]>)]
fn cut(bytes: &[u8], offset: u32, len: u32) -> Option<&[u8]> {
    let start = usize::try_from(offset).ok()?;
    bytes.get(start..start.checked_add(usize::try_from(len).ok()?)?)
}
