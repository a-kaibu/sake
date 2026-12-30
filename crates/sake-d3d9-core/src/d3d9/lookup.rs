//! テクスチャと面の中身を、番地から引く。

use sake_core::end::Broken;
use sake_winapi::step::Halt;

use super::calling::{kind, kind_mut, refused};
use super::cases::D3d9Case;
use super::image::{Image, POOL_DEFAULT, Pixels, USAGE_RENDERTARGET};
use super::object::{Class, Kind, Private, Surface};
use super::texture::{Place, Texture};
use crate::common::lives::keeper;
use crate::common::table::Table;

#[cfg(test)]
mod tests;

/// テクスチャ `this`。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: テクスチャの状態 @test(tests::images_are_found_through_their_texture)
pub(crate) fn texture(objects: &Table<Kind, Private>, this: u32) -> Result<&Texture, Halt> {
    let Kind::Texture(texture) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotTexture));
    };
    Ok(texture)
}

/// [`texture`] の書き換えられる形。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: テクスチャの状態 @test(tests::images_are_found_through_their_texture)
pub(crate) fn texture_mut(objects: &mut Table<Kind, Private>, this: u32) -> Result<&mut Texture, Halt> {
    let Kind::Texture(texture) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotTexture));
    };
    Ok(texture)
}

/// 面 `this` の中身。テクスチャの段の面はテクスチャの段の中身。
///
/// # 契約
/// - 拒む: IDirect3DSurface9 でなければ止まる
/// - 後: 面の中身 @test(tests::images_are_found_through_their_texture)
pub(crate) fn image(objects: &Table<Kind, Private>, this: u32) -> Result<&Image, Halt> {
    let Kind::Surface(surface) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotSurface));
    };
    match surface {
        Surface::Back { image, .. } | Surface::Own { image, .. } => Ok(image),
        Surface::Level { texture: owner, face, level } => texture(objects, *owner)?.image(Place { face: *face, level: *level }).ok_or(Halt::Broken(Broken::State("面の指すテクスチャの段が無い"))),
    }
}

/// 面 `this` の、写す・塗る方法の規則が見る種類。
///
/// # 契約
/// - 拒む: IDirect3DSurface9 でなければ止まる
/// - 後: 画素の置き場所・使い道・持ち主から決まる種類 @test(tests::images_are_found_through_their_texture)
pub fn class(objects: &Table<Kind, Private>, this: u32) -> Result<Class, Halt> {
    let image = image(objects, this)?;
    Ok(if matches!(image.pixels, Pixels::Depth(_)) {
        Class::Depth
    } else if image.shape.pool != POOL_DEFAULT {
        Class::Memory
    } else if image.shape.usage & USAGE_RENDERTARGET != 0 {
        Class::Target
    } else if keeper(objects, this) == this {
        Class::Plain
    } else {
        Class::Texture
    })
}
