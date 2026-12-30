//! 開いた番の画素を、文脈を通さずに書いて読む方法 (ID3D11Device3::WriteToSubresource・ReadFromSubresource)。
//!
//! どちらも番地を渡さない Map で開いた DEFAULT のテクスチャの番にだけ働く。開いた写し方が書き (読み) を含まなければ何も変えない
//! (guest/d3d11subres.golden)。

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::binding::{Rows, gather, read_box};
use super::contents::{extract, resource_of, scatter};
use super::lookup::{device, missing};
use super::resources::found;
use crate::cases::D3d11CoreCase;
use crate::copy::{Count, Region, Strides, inside, rows, starts};
use crate::lives::{Id, Objects};
use crate::map::Access;
use crate::resource::Part;

#[cfg(test)]
mod tests;

/// 読み書きの方法の、オブジェクトの表とゲストのメモリ。
pub struct Storing<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 呼び出しの、装置と資源と番と箱。
#[derive(Clone, Copy)]
struct Asked {
    this: ComObject,
    resource: ComObject,
    sub: Index,
    corners: Va,
}

/// 開いた番の箱。開いた写し方が `wanted` を満たさないか、箱が空なら `None`。
fn opened(state: &mut Storing<'_>, asked: Asked, wanted: fn(Access) -> bool) -> Result<Option<(Id, Part, Region)>, Halt> {
    device(state.objects, asked.this.0)?;
    let (id, _) = found(state.objects, asked.resource)?;
    let resource = resource_of(state.objects, id).map_err(|_| Halt::Refused(D3d11CoreCase::NotResource.into()))?;
    let (Some(part), Some(&kind)) = (resource.part(asked.sub.0), resource.opened.get(&asked.sub.0)) else {
        return Err(Halt::Refused(D3d11CoreCase::SubresourceClosed.into()));
    };
    let block = resource.unit.block;
    let Some(region) = read_box(&mut state.guest, asked.corners, part.level.size)? else { return Ok(None) };
    if !inside(region, part.level.size, block) {
        return Err(Halt::Refused(D3d11CoreCase::OutsideResource.into()));
    }
    let access = Access::of(kind).ok_or_else(|| missing("開いた番の写し方"))?;
    Ok(wanted(access).then_some((id, part, region)))
}

/// ID3D11Device3::WriteToSubresource。
///
/// # 契約
/// - 拒む: 装置と資源でないか、開いていない番か、番の外の箱か、読めない番地
/// - 後: 書きで開いた番の箱の画素を、行の歩幅 `row`・面の歩幅 `slice` のゲストのメモリから写す。空の箱と読みだけの番は何も変えない @test(sake_d3d11_core::object::storing::tests::only_an_opened_subresource_is_stored) @test(sake::guests d3d11subres::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn write_to_subresource(mut state: Storing<'_>, (this, resource, sub, corners, data, row, slice): (ComObject, ComObject, Index, Va, Va, DataLength, DataLength)) -> Result<Answer, Halt> {
    let asked = Asked { this, resource, sub, corners };
    let Some((id, part, region)) = opened(&mut state, asked, Access::writes)? else { return Ok(Answer::new(0)) };
    let unit = resource_of(state.objects, id)?.unit;
    let bytes = gather(&mut state.guest, unit, region.1, Rows { at: data, row, slice })?;
    scatter(state.objects, &mut state.guest, id, part, region, &bytes)?;
    Ok(Answer::new(0))
}

/// ID3D11Device3::ReadFromSubresource。
///
/// # 契約
/// - 拒む: 装置と資源でないか、開いていない番か、番の外の箱か、書けない番地
/// - 後: 読みで開いた番の箱の画素を、行の歩幅 `row`・面の歩幅 `slice` のゲストのメモリへ写す。空の箱と書きだけの番は何も書かない @test(sake_d3d11_core::object::storing::tests::only_an_opened_subresource_is_stored) @test(sake::guests d3d11subres::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn read_from_subresource(mut state: Storing<'_>, (this, data, row, slice, resource, sub, corners): (ComObject, Va, DataLength, DataLength, ComObject, Index, Va)) -> Result<Answer, Halt> {
    let asked = Asked { this, resource, sub, corners };
    let Some((id, part, region)) = opened(&mut state, asked, Access::reads)? else { return Ok(Answer::new(0)) };
    let unit = resource_of(state.objects, id)?.unit;
    let (len, high, deep) = rows(unit, region.1).ok_or_else(|| missing("読む範囲の行"))?;
    let len = usize::try_from(len).map_err(|_| missing("読む行の長さ"))?;
    let places = starts(data.get(), Strides { row: row.0, slice: slice.0 }, Count { high, deep }).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
    let bytes = extract(state.objects, &mut state.guest, id, part, region)?;
    for (place, line) in places.into_iter().zip(bytes.chunks(len.max(1))) {
        state.guest.write(Va::new(place), line)?;
    }
    Ok(Answer::new(0))
}
