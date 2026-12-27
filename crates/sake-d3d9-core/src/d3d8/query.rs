//! 面・立体の段・テクスチャの形を尋ねる方法と、SetLOD。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 自分の中身を持つ描く先と深度の面の見せるバイト数は 0。SetLOD は MANAGED のテクスチャ
//! だけが番号を据える。

use sake_core::end::Broken;
use sake_winapi::args::{ComObject, Index, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::image::{POOL_MANAGED, Shape, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET};
use super::resource::Resourcing;
use super::texture::{Mips, Subresource};
use super::update::Layout;
use super::words::write_words;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// テクスチャの段の並びと、使う最も細かい段。
pub struct Textured<'a> {
    /// 種類。
    pub layout: Layout,
    /// 面ごとの段の数。
    pub levels: u32,
    /// 使う最も細かい段。
    pub lod: &'a mut u32,
}

/// 面か立体の段の中身のある所。
#[derive(Clone, Copy, Debug)]
pub enum Pictured {
    /// 自分の中身を持つ面。
    Surface(Shape),
    /// テクスチャの `index` 番目の段。
    Level {
        /// テクスチャのオブジェクト。
        texture: u32,
        /// 段の番号。
        index: usize,
    },
    /// 面でも段でもない。
    Other,
}

/// 形を尋ねる方法が種類に尋ねること。
pub trait Shaped: Sized {
    /// テクスチャならその段の並び。
    fn textured(&mut self) -> Option<Textured<'_>>;

    /// テクスチャの `index` 番目の段の形。
    fn level_shape(&self, index: usize) -> Option<Shape>;

    /// 面か立体の段の中身のある所。
    fn pictured(&self) -> Pictured;
}

/// 扱わない使い方で止まる。
fn not_object() -> Halt {
    Halt::Refused(D3d8Case::NotDirect3dObject.into())
}

/// テクスチャ `this` の段の並びの、`ask` の答え。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: `ask` の答え @test(tests::a_managed_texture_keeps_its_lod)
fn with_texture<K: Shaped, T>(objects: &mut Table<K>, this: ComObject, ask: impl FnOnce(Textured<'_>) -> T) -> Result<T, Halt> {
    objects.get_mut(&this.0).and_then(|object| object.kind.textured()).map(ask).ok_or_else(not_object)
}

/// テクスチャ `texture` の `index` 番目の段の形。
///
/// # 契約
/// - 拒む: テクスチャが無ければ `None`、段が無ければ `None`
/// - 後: 段の形 @test(tests::a_level_shows_its_shape)
fn level_shape<K: Shaped>(objects: &Table<K>, texture: u32, index: usize) -> Option<Shape> {
    objects.get(&texture)?.kind.level_shape(index)
}

/// 形 `shape` の画素のバイト数。
fn bytes(shape: Shape) -> Result<u32, Halt> {
    shape.bytes().ok_or(Halt::Broken(Broken::State("面のバイト数")))
}

/// 面か立体の段 `this` の形と、自分の中身を持つ面か。
///
/// # 契約
/// - 拒む: 面でも段でもなければ止まる
/// - 後: 段の面ならテクスチャの段の形 @test(tests::a_level_shows_its_shape)
pub(super) fn pictured<K: Shaped>(objects: &Table<K>, this: ComObject) -> Result<(Shape, bool), Halt> {
    match objects.get(&this.0).ok_or_else(not_object)?.kind.pictured() {
        Pictured::Surface(shape) => Ok((shape, true)),
        Pictured::Level { texture, index } => level_shape(objects, texture, index).map(|shape| (shape, false)).ok_or(Halt::Broken(Broken::State("面の指すテクスチャの段が無い"))),
        Pictured::Other => Err(not_object()),
    }
}

/// IDirect3DSurface8::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら止まる
/// - 後: D3DSURFACE_DESC を書いて D3D_OK。自分の中身を持つ描く先と深度の面のバイト数は 0 @test(tests::a_level_shows_its_shape)
pub fn get_desc<K: Shaped>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let (shape, own) = pictured(objects, this)?;
    let attached = own && matches!(shape.usage, USAGE_RENDERTARGET | USAGE_DEPTHSTENCIL);
    let size = if attached { 0 } else { bytes(shape)? };
    write_words(&mut guest, out, &shape.surface_desc(size))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVolume8::GetDesc。
///
/// # 契約
/// - 拒む: 立体の段でないか、書けない出力先なら止まる
/// - 後: D3DVOLUME_DESC を書いて D3D_OK @test(tests::a_level_shows_its_shape)
pub fn get_volume_desc<K: Shaped>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let (shape, _) = pictured(objects, this)?;
    let words = shape.volume_desc().ok_or(Halt::Broken(Broken::State("面のバイト数")))?;
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DBaseTexture8::GetLevelCount。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段の数 @test(tests::a_managed_texture_keeps_its_lod)
pub fn get_level_count<K: Shaped>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    with_texture(state.objects, this, |texture| Answer::new(texture.levels))
}

/// IDirect3DTexture8::GetLevelDesc — 立方体と立体のテクスチャも同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、書けない出力先なら止まる
/// - 後: 段の D3DSURFACE_DESC (立体は D3DVOLUME_DESC) を書いて D3D_OK。無い段は何も書かず INVALIDCALL @test(tests::a_level_shows_its_shape)
pub fn get_level_desc<K: Shaped>(state: Resourcing<'_, K>, (this, level, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let (layout, levels) = with_texture(objects, this, |texture| (texture.layout, texture.levels))?;
    let index = Mips { layout, levels }.index(Subresource { face: 0, level: level.0 });
    let Some(shape) = index.and_then(|index| level_shape(objects, this.0, index)) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    let words = if layout == Layout::Volume { shape.volume_desc().ok_or(Halt::Broken(Broken::State("面のバイト数")))? } else { shape.surface_desc(bytes(shape)?) };
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DBaseTexture8::SetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 前の番号。MANAGED なら番号 (終わりの段まで) を据え、他はいつも 0 @test(tests::a_managed_texture_keeps_its_lod)
pub fn set_lod<K: Shaped>(state: Resourcing<'_, K>, (this, lod): (ComObject, Number)) -> Result<Answer, Halt> {
    let objects = state.objects;
    let managed = level_shape(objects, this.0, 0).is_some_and(|shape| shape.pool == POOL_MANAGED);
    with_texture(objects, this, |texture| {
        let last = texture.levels.saturating_sub(1);
        Answer::new(if managed { core::mem::replace(texture.lod, lod.0.min(last)) } else { 0 })
    })
}

/// IDirect3DBaseTexture8::GetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 据えた番号 @test(tests::a_managed_texture_keeps_its_lod)
pub fn get_lod<K: Shaped>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    with_texture(state.objects, this, |texture| Answer::new(*texture.lod))
}
