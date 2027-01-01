//! IDirect3DTexture8・IDirect3DCubeTexture8・IDirect3DVolumeTexture8: 作ること、段の形、段の Lock、書き換えた所。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 段の数 0 は 1x1 までの全ての段。作れない形はどれも D3DERR_INVALIDCALL で NULL を書く。
//! DEFAULT の動的でないテクスチャは Lock できない。

pub(super) use sake_d3d9_core::d3d8::update::Layout;
use sake_save::Save;
use sake_ordered::BTreeMap;

use sake_d3d9_core::d3d8::texture::{Form, Offsets};
use super::image::{Area, Image, Place, Shape};
use super::D3d8;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake::win::state;

/// テクスチャの状態。
#[derive(Debug, Save)]
pub(super) struct Texture {
    /// 種類。
    pub(super) layout: Layout,
    /// 段の数。
    pub(super) levels: u32,
    /// 段。立方体は面ごとに続く。
    pub(super) images: Vec<Image>,
    /// 全ての段を置いたゲストのメモリの先頭。
    pub(super) memory: Option<Va>,
    /// 使う最も細かい段。
    pub(super) lod: u32,
    /// SYSTEMMEM (UpdateTexture が写す) と MANAGED (描画の写しへ送る) の、面ごとの書き換えた所。
    pub(super) dirty: Vec<Dirty<Area>>,
    /// 渡した段の面と立体の段。
    pub(super) handed: BTreeMap<usize, u32>,
}

impl Texture {
    /// 初めの段の形。
    ///
    /// # 契約
    /// - 拒む: 段が無ければ `None`
    /// - 後: 形 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    pub(super) fn first(&self) -> Option<Shape> {
        self.images.first().map(|image| image.shape)
    }
}

/// 頼み `form` の `levels` 段の中身。
///
/// # 契約
/// - 拒む: 尽きた資源か、32 ビットに収まらない大きさなら `End`
/// - 後: 段と、CPU が Lock できるなら全ての段を続けて置いたゲストのメモリ (DEFAULT で動的でなければホスト) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Form, u32) -> Result<(Vec<Image>, Option<Va>), End>)]
fn place_levels(ctx: &mut Ctx<'_, '_, D3d8>, form: Form, levels: u32) -> Result<(Vec<Image>, Option<Va>), End> {
    let shapes = form.shapes(levels);
    let mut images = Vec::with_capacity(shapes.len());
    if form.is_hosted() {
        for shape in shapes {
            images.push(Image::hosted(shape)?);
        }
        return Ok((images, None));
    }
    let offsets = Offsets::of(&shapes).ok_or(state("テクスチャのバイト数"))?;
    let base = ctx.surface_memory(offsets.total)?;
    for (shape, address) in shapes.into_iter().zip(offsets.at(base.get())) {
        images.push(Image::new(shape, Place::Guest(Va::new(address.ok_or(state("テクスチャの段の番地"))?))));
    }
    Ok((images, Some(base)))
}

/// 頼み `form` の `levels` 段を持つ、中身が 0 のテクスチャ。
///
/// # 契約
/// - 拒む: [`place_levels`] の拒むもの
/// - 後: 段を持ち、面ごとの全体を書き換えた所にしたテクスチャ @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
pub(super) fn make_texture(ctx: &mut Ctx<'_, '_, D3d8>, form: Form, levels: u32) -> Result<Texture, End> {
    let (images, memory) = place_levels(ctx, form, levels)?;
    let dirty = (0..form.layout.faces()).map(|_| Dirty::all(form.shape.area())).collect();
    Ok(Texture { layout: form.layout, levels, images, memory, lod: 0, dirty, handed: BTreeMap::new() })
}
