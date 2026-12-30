//! 資源の中身の読み書き。中身はホストが持つか、写像できるゲストのメモリの領域にある。段と枚の置き方は [`crate::layout`]。

use sake_raster::shading::contents::Contents;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::Kind;
use super::child::Child;
use super::lookup::{missing, object_of};
use super::parts::{Memory, Resource};
use super::resources::root_of;
use crate::address::{Table, Window};
use crate::copy::{Region, lines};
use crate::draw::Span;
use crate::lives::{Id, Objects};
use crate::resource::Part;

#[cfg(test)]
mod tests;

/// 中身の外を触った。
const fn outside() -> Halt {
    missing("資源の中身の外を触った")
}

/// 資源 `id` (開いた共有の資源なら元の資源) の資源。
///
/// # 契約
/// - 拒む: 資源でなければ内部の不変条件の違反
/// - 後: 中身を持つ資源 @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back)
///
/// # Errors
///
/// 資源でなければ `Halt`。
pub fn resource_of(objects: &Objects<Kind>, id: Id) -> Result<&Resource, Halt> {
    let root = root_of(&object_of(objects, id)?.kind, id);
    match &object_of(objects, root)?.kind {
        Kind::Child(Child::Resource(resource)) => Ok(resource),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(missing("資源でないオブジェクト")),
    }
}

/// [`resource_of`] の書き換えられる形。
fn resource_mut(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Resource, Halt> {
    let root = root_of(&object_of(objects, id)?.kind, id);
    match &mut objects.get_mut(root).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Child(Child::Resource(resource)) => Ok(resource),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(missing("資源でないオブジェクト")),
    }
}

/// 写像できる資源の領域 `base` の `offset` の番地。
fn placed(base: Va, offset: u32) -> Result<Va, Halt> {
    Table { base: base.get(), stride: 1 }.at(offset).map(Va::new).ok_or_else(|| missing("資源の中身の位置"))
}

/// 資源 `id` の中身の範囲 `span`。
///
/// # 契約
/// - 拒む: 資源でないか中身の外は内部の不変条件の違反、読めない区画は障害
/// - 後: 塗った中身の範囲 (続けて読んでも塗るのは一度) @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn read(objects: &mut Objects<Kind>, guest: &mut Guest<'_>, id: Id, span: Span) -> Result<Vec<u8>, Halt> {
    let Span { offset, len } = span;
    let size = usize::try_from(len).map_err(|_| missing("資源の中身の長さ"))?;
    let base = match &mut resource_mut(objects, id)?.memory {
        Memory::Host(contents) => {
            contents.settle();
            return Window { offset, len: size }.of(&contents.bytes()).map(<[u8]>::to_vec).ok_or_else(outside);
        }
        Memory::Guest(base) => *base,
    };
    guest.read_vec(placed(base, offset)?, size)
}

/// 資源 `id` の中身の `offset` から `bytes` を書く。
///
/// # 契約
/// - 拒む: 資源でないか中身の外は内部の不変条件の違反、書けない区画は障害
/// - 後: 範囲が `bytes` @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn write(objects: &mut Objects<Kind>, guest: &mut Guest<'_>, id: Id, offset: u32, bytes: &[u8]) -> Result<(), Halt> {
    let base = match &mut resource_mut(objects, id)?.memory {
        Memory::Host(contents) => {
            return contents.change(|all| {
                let place = Window { offset, len: bytes.len() }.of_mut(all);
                place.ok_or_else(outside)?.copy_from_slice(bytes);
                Ok(())
            });
        }
        Memory::Guest(base) => *base,
    };
    guest.write(placed(base, offset)?, bytes)
}

/// 資源 `id` の全体の、今の中身 (後で資源が変わっても変わらない)。
///
/// # 契約
/// - 拒む: 資源でなければ内部の不変条件の違反、読めない区画は障害
/// - 後: 全体の中身 @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn whole(objects: &Objects<Kind>, guest: &mut Guest<'_>, id: Id) -> Result<Contents, Halt> {
    let resource = resource_of(objects, id)?;
    match &resource.memory {
        Memory::Host(contents) => Ok(contents.clone()),
        Memory::Guest(base) => {
            let len = usize::try_from(resource.total().ok_or_else(outside)?).map_err(|_| missing("資源の中身の長さ"))?;
            guest.read_vec(*base, len).map(Contents::of)
        }
    }
}

/// 資源 `id` の番 `part` の範囲を、詰めた行の並びに読む。
///
/// # 契約
/// - 前: 範囲は段の中 @caller
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 面・行の順に詰めたバイト列 @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn extract(objects: &mut Objects<Kind>, guest: &mut Guest<'_>, id: Id, part: Part, region: Region) -> Result<Vec<u8>, Halt> {
    let (starts, len) = lines(resource_of(objects, id)?.unit, part, region).ok_or_else(|| missing("資源の範囲の位置"))?;
    let mut all = Vec::new();
    for start in starts {
        all.extend_from_slice(&read(objects, guest, id, Span { offset: start, len })?);
    }
    Ok(all)
}

/// 詰めた行の並び `bytes` を、資源 `id` の番 `part` の範囲へ書く。
///
/// # 契約
/// - 前: 範囲は段の中で、`bytes` は範囲の行の全て @caller
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 範囲の画素が `bytes` @test(sake_d3d11_core::object::contents::tests::written_bytes_are_read_back) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn scatter(objects: &mut Objects<Kind>, guest: &mut Guest<'_>, id: Id, part: Part, region: Region, bytes: &[u8]) -> Result<(), Halt> {
    let (starts, len) = lines(resource_of(objects, id)?.unit, part, region).ok_or_else(|| missing("資源の範囲の位置"))?;
    let len = usize::try_from(len).map_err(|_| missing("資源の行の長さ"))?;
    for (start, row) in starts.into_iter().zip(bytes.chunks(len.max(1))) {
        write(objects, guest, id, start, row)?;
    }
    Ok(())
}
