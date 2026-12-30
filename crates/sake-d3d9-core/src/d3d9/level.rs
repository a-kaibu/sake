//! テクスチャの使う段: SetLOD・GetLOD と、段を自動で作る方法。
//!
//! 実機 (guest/d3d9own.golden): SetLOD は、段を自動で作らない MANAGED のテクスチャだけが覚える。SetAutoGenFilterType は、段を自動で
//! 作らないテクスチャでも点・線形・異方の三つを覚える。

use sake_core::end::Broken;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::step::{Answer, Halt};

use super::calling::Calling;
use super::image::{POOL_MANAGED, USAGE_AUTOGEN};
use super::lookup::{texture, texture_mut};
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// IDirect3DBaseTexture9::SetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 前の番号。段を自動で作らない MANAGED のテクスチャは最後の段までに収めた `lod` を覚え、他はいつも 0 @test(tests::only_a_managed_texture_keeps_its_level)
pub fn set_lod(state: Calling<'_>, (this, lod): (ComObject, Number)) -> Result<Answer, Halt> {
    let shapes = texture(state.objects, this.0)?.shapes();
    let shape = shapes.first().ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
    let last = u32::try_from(shapes.len()).map_err(|_| Halt::Broken(Broken::State("テクスチャの段の数")))?.saturating_sub(1);
    let next = if shape.pool == POOL_MANAGED && shape.usage & USAGE_AUTOGEN == 0 { lod.0.min(last) } else { 0 };
    Ok(Answer::new(std::mem::replace(&mut texture_mut(state.objects, this.0)?.lod, next)))
}

/// IDirect3DBaseTexture9::GetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 覚えた、使う一番細かい段の番号 @test(tests::only_a_managed_texture_keeps_its_level)
pub fn get_lod(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(texture(state.objects, this.0)?.lod))
}

/// IDirect3DBaseTexture9::SetAutoGenFilterType。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 点 (1)・線形 (2)・異方 (3) なら覚えて D3D_OK、他は何も変えず INVALIDCALL @test(tests::three_filters_are_kept)
pub fn set_auto_gen_filter_type(state: Calling<'_>, (this, filter): (ComObject, Flags)) -> Result<Answer, Halt> {
    let texture = texture_mut(state.objects, this.0)?;
    if !matches!(filter.0, 1..=3) {
        return Ok(Answer::new(INVALIDCALL));
    }
    texture.filter = filter.0;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DBaseTexture9::GetAutoGenFilterType。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 覚えた取り方 (設定していなければ線形の 2) @test(tests::three_filters_are_kept)
pub fn get_auto_gen_filter_type(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(texture(state.objects, this.0)?.filter))
}

/// IDirect3DBaseTexture9::GenerateMipSubLevels — 自動で作る段は見えず、描くときは一番大きい段だけを使う。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 何も変えず 0 @test(tests::three_filters_are_kept)
pub fn generate_mip_sub_levels(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    texture(state.objects, this.0)?;
    Ok(Answer::new(0))
}
