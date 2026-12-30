//! Lock する・写す相手: 面のオブジェクトか、テクスチャの段。

use sake_core::end::Broken;
use sake_raster::geom::Rect;
use sake_winapi::step::Halt;

use crate::common::table::Table;
use crate::d3d9::calling::{kind, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::image::Image;
use crate::d3d9::lookup::{image, texture, texture_mut};
use crate::d3d9::object::{Kind, Private, Surface};
use crate::d3d9::texture::Place;

/// Lock する・写す相手。
#[derive(Clone, Copy, Debug)]
pub enum Spot {
    /// 面のオブジェクト。
    Surface(u32),
    /// テクスチャのオブジェクトと、在ることを確かめた段の場所。
    Level(u32, Place),
}

impl Spot {
    /// 相手の中身。
    ///
    /// # Errors
    /// 面でもテクスチャの段でもないとき。
    pub fn image(self, objects: &Table<Kind, Private>) -> Result<&Image, Halt> {
        match self {
            Spot::Surface(this) => image(objects, this),
            Spot::Level(this, place) => texture(objects, this)?.image(place).ok_or(Halt::Broken(Broken::State("Lock するテクスチャの段が無い"))),
        }
    }

    /// [`Spot::image`] の書き換えられる形。
    ///
    /// # Errors
    /// 面でもテクスチャの段でもないとき。
    pub fn image_mut(self, objects: &mut Table<Kind, Private>) -> Result<&mut Image, Halt> {
        let (owner, place) = match self {
            Spot::Level(this, place) => (Some(this), place),
            Spot::Surface(this) => match kind(objects, this)? {
                Kind::Surface(Surface::Level { texture, face, level }) => (Some(*texture), Place { face: *face, level: *level }),
                Kind::Surface(Surface::Back { .. } | Surface::Own { .. }) => (None, Place::FIRST),
                Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => return Err(refused(D3d9Case::NotSurface)),
            },
        };
        if let Some(owner) = owner {
            return texture_mut(objects, owner)?.image_mut(place).ok_or(Halt::Broken(Broken::State("面の指すテクスチャの段が無い")));
        }
        let Spot::Surface(this) = self else {
            return Err(Halt::Broken(Broken::State("持ち主の無いテクスチャの段")));
        };
        let Some(Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. })) = objects.get_mut(&this).map(|object| &mut object.kind) else {
            return Err(refused(D3d9Case::NotSurface));
        };
        Ok(image)
    }

    /// 相手がテクスチャの一番大きい段なら、矩形 `part` を汚す (IDirect3DDevice9::UpdateTexture が写す所)。
    ///
    /// # 契約
    /// - 拒む: 面かテクスチャでなければ止まる
    /// - 後: テクスチャの一番大きい段なら `part` が汚れ、他は何も変わらない @test(tests::a_write_lock_soils_the_largest_level)
    pub fn soil(self, objects: &mut Table<Kind, Private>, part: Rect<u32>) -> Result<(), Halt> {
        let largest = match self {
            Spot::Level(this, Place { face, level: 0 }) => Some((this, face)),
            Spot::Level(_, _) => None,
            Spot::Surface(this) => match kind(objects, this)? {
                Kind::Surface(Surface::Level { texture, face, level: 0 }) => Some((*texture, *face)),
                Kind::Surface(Surface::Level { .. } | Surface::Back { .. } | Surface::Own { .. }) => None,
                Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => return Err(refused(D3d9Case::NotSurface)),
            },
        };
        if let Some((owner, face)) = largest {
            texture_mut(objects, owner)?.soil(face, part).ok_or(Halt::Broken(Broken::State("段の無いテクスチャ")))?;
        }
        Ok(())
    }
}
