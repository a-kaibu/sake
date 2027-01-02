//! 描く先と深度の面: 作る・据える・読む方法と、使えるテクスチャのメモリの量。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): 描く先を据えると、同じ面でも視野と切り取りの矩形はその面の全体になる。据えた面の見せる参照は
//! 増えず、参照が 0 になっても外すまで残る。描く先にできない面と NULL は D3DERR_INVALIDCALL で何も変えない。

use sake_core::end::Broken;
use sake_raster::geom::Size;
use sake_winapi::args::{Bool32, ComObject, D3dFormat, Index, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::bits::{A8R8G8B8, DepthFormat, X8R8G8B8};
use super::calling::{Calling, NewChild, Wanted, device, device_mut, refused, stopped, write_words};
use super::cases::D3d9Case;
use super::image::window::Opening;
use super::image::{Image, LARGEST, POOL_DEFAULT, Pixels, TARGETS, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET};
use super::lookup::{class, image};
use super::making::{Making, Outcome};
use super::object::{Class, Kind, Private, Surface};
use super::sizes::{texture_memory_left, total};
use super::surface::Shape;
use crate::common::lives::{Cleanup, pin, retain, unpin};
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL, NOTFOUND};

#[cfg(test)]
mod tests;

/// 測った最も長い深度の面の一辺。テクスチャの限りより長い一辺も作れる。
const LONGEST: u32 = LARGEST + 1;

/// IDirect3DDevice9::SetRenderTarget の、答えと返すもの。
pub struct SetRenderTarget;

impl Reclaiming for SetRenderTarget {
    type Args = (ComObject, Index, ComObject);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetRenderTarget。
    ///
    /// # 契約
    /// - 拒む: 装置でない、1 番から 4 番、NULL でも面でもないものなら止まる
    /// - 後: 描く先にできる面なら 0 番の描く先はその面、視野と切り取りの矩形はその全体で D3D_OK。前の描く先は、参照が無ければ消える。4 番を超える番号・NULL・描く先にできない面なら INVALIDCALL で何も変わらない @test(tests::only_a_target_can_be_drawn_on)
    /// - 順序: 据え替えてから前の描く先を消す
    /// - 失敗: 変えうる objects — 据え替えた後で前の描く先を消せずに止まる
    fn run(state: Calling<'_>, (this, index, surface): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let objects = state.objects;
        let answer = |value| Ok((value, Cleanup::default()));
        device(objects, this.0)?;
        match index.0 {
            0 => {}
            1..=TARGETS => return Err(refused(D3d9Case::TargetIndex)),
            _ => return answer(INVALIDCALL),
        }
        if surface.0 == 0 {
            return answer(INVALIDCALL);
        }
        let shape = image(objects, surface.0)?.shape;
        if shape.usage & USAGE_RENDERTARGET == 0 {
            return answer(INVALIDCALL);
        }
        pin(objects, surface.0).map_err(stopped)?;
        let device = device_mut(objects, this.0)?;
        let before = std::mem::replace(&mut device.target, surface.0);
        device.state.fit(Size { width: shape.width, height: shape.height });
        Ok((D3D_OK, unpin(objects, before).map_err(stopped)?))
    }
}

/// IDirect3DDevice9::CreateRenderTarget の判断。
pub struct RenderTarget;

impl Making for RenderTarget {
    type Args = (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va);

    /// IDirect3DDevice9::CreateRenderTarget。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、標本を重ねる面、X8R8G8B8 でも A8R8G8B8 でもない形式、16384 より大きい一辺、書けない出力先なら止まる
    /// - 後: 一辺が 0 なら INVALIDCALL と NULL、他は画素の全て 0 の新しい描く先の面を作る @test(tests::a_target_is_made_with_a_side)
    fn run(state: Calling<'_>, (this, width, height, format, samples, quality, lockable, out, shared): Self::Args) -> Result<Outcome, Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        if !matches!((format.0, samples.0, quality.0), (X8R8G8B8 | A8R8G8B8, 0, 0)) || width.0 > LARGEST || height.0 > LARGEST {
            return Err(refused(D3d9Case::TargetShape));
        }
        if width.0 == 0 || height.0 == 0 {
            write_words(&mut guest, out, &[0])?;
            return Ok(Outcome::Answer(INVALIDCALL));
        }
        let shape = Shape { format: format.0, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: width.0, height: height.0, depth: 1 };
        let kind = if lockable.0 != 0 {
            Wanted::Windowed(shape)
        } else {
            let image = Image::hosted(shape).ok_or(Halt::Broken(Broken::State("CPU が Lock できない面の大きさ")))?;
            Wanted::Ready(Kind::Surface(Surface::Own { device: this.0, image }))
        };
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateRenderTarget", device: this.0, kind }, out))
    }
}

/// 装置 `device` の DEFAULT の資源のバイト数の和。
///
/// # 契約
/// - 拒む: 面のバイト数が 32 ビットに収まらなければ止まる
/// - 後: 装置の面・テクスチャの段・頂点とインデックスのバッファのうち、置き場所が DEFAULT のもののバイト数の和 @test(tests::default_resources_take_video_memory)
fn video_bytes(objects: &Table<Kind, Private>, device: u32) -> Result<u64, Halt> {
    let mut lengths = Vec::new();
    for object in objects.values() {
        if object.kind.owner() != Some(device) {
            continue;
        }
        let images = match &object.kind {
            Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) => std::slice::from_ref(image).iter().collect(),
            Kind::Texture(texture) => texture.images(),
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => {
                if buffer.pool == POOL_DEFAULT {
                    lengths.push(buffer.length);
                }
                Vec::new()
            }
            Kind::Factory | Kind::Device(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Vec::new(),
        };
        for image in images {
            if image.shape.pool == POOL_DEFAULT {
                lengths.push(image.shape.total_bytes().ok_or(Halt::Broken(Broken::State("面のバイト数")))?);
            }
        }
    }
    Ok(total(lengths))
}

/// IDirect3DDevice9::GetAvailableTextureMem。
///
/// # 契約
/// - 拒む: 装置でないか、資源のバイト数が 32 ビットに収まらなければ止まる
/// - 後: 装置の DEFAULT の資源のバイト数の [`texture_memory_left`] @test(tests::default_resources_take_video_memory)
pub fn get_available_texture_mem(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    device(state.objects, this.0)?;
    Ok(Answer::new(texture_memory_left(video_bytes(state.objects, this.0)?)))
}

/// 形式 `format`、標本の数と質 `samples` の深度の面の中身。
///
/// # 契約
/// - 後: 深度の使い道で DEFAULT に置く面。Lock できる形式なら Lock できる @test(tests::a_depth_surface_is_made_in_default)
#[must_use]
pub const fn depth_image(format: DepthFormat, Size { width, height }: Size<u32>, samples: [u32; 2]) -> Image {
    let mut image = Image::new(Shape { format: format.word(), usage: USAGE_DEPTHSTENCIL, pool: POOL_DEFAULT, width, height, depth: 1 }, Pixels::Depth(samples));
    if format.lockable() {
        image.opening = Opening::Depth;
    }
    image
}

/// IDirect3DDevice9::CreateDepthStencilSurface の判断。
pub struct DepthStencil;

impl Making for DepthStencil {
    type Args = (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va);

    /// IDirect3DDevice9::CreateDepthStencilSurface。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、測っていない標本の組か大きさ、書けない出力先なら止まる
    /// - 後: 新しい深度の面を作る。深度の面にならない形式か 0 の一辺は NULL を書いて INVALIDCALL @test(tests::a_depth_surface_is_made_in_default)
    fn run(state: Calling<'_>, (this, width, height, format, samples, quality, _discard, out, shared): Self::Args) -> Result<Outcome, Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        if !matches!((samples.0, quality.0), (0, 0 | 1) | (1 | 2, 0)) || width.0 > LONGEST || height.0 > LONGEST {
            return Err(refused(D3d9Case::DepthShape));
        }
        let Some(format) = DepthFormat::from_word(format.0).filter(|_| width.0 != 0 && height.0 != 0) else {
            write_words(&mut guest, out, &[0])?;
            return Ok(Outcome::Answer(INVALIDCALL));
        };
        let image = depth_image(format, Size { width: width.0, height: height.0 }, [samples.0, quality.0]);
        let kind = Kind::Surface(Surface::Own { device: this.0, image });
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateDepthStencilSurface", device: this.0, kind: Wanted::Ready(kind) }, out))
    }
}

/// IDirect3DDevice9::SetDepthStencilSurface の、答えと返すもの。
pub struct SetDepthStencilSurface;

impl Reclaiming for SetDepthStencilSurface {
    type Args = (ComObject, ComObject);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetDepthStencilSurface。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、Direct3D 9 の面でないオブジェクトなら止まる
    /// - 後: 深度の面なら据えて D3D_OK で、見せる参照は変わらない。NULL なら外して D3D_OK、深度の面でない面なら据えた面を変えず INVALIDCALL @test(tests::a_depth_surface_is_bound_and_read)
    /// - 失敗: 変えうる objects — 据えた後で前の面を消せずに止まる
    fn run(state: Calling<'_>, (this, surface): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let objects = state.objects;
        device(objects, this.0)?;
        let next = if surface.0 == 0 { None } else { Some(surface.0) };
        if let Some(surface) = next {
            if class(objects, surface)? != Class::Depth {
                return Ok((INVALIDCALL, Cleanup::default()));
            }
            pin(objects, surface).map_err(stopped)?;
        }
        let before = std::mem::replace(&mut device_mut(objects, this.0)?.depth, next);
        let cleanup = match before {
            Some(before) => unpin(objects, before).map_err(stopped)?,
            None => Cleanup::default(),
        };
        Ok((D3D_OK, cleanup))
    }
}

/// IDirect3DDevice9::GetDepthStencilSurface。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 深度の面が在れば書いてその参照が一つ増え、無ければ NULL を書いて NOTFOUND @test(tests::a_depth_surface_is_bound_and_read)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_depth_stencil_surface(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Some(depth) = device(objects, this.0)?.depth else {
        write_words(&mut guest, out, &[0])?;
        return Ok(Answer::new(NOTFOUND));
    };
    retain(objects, depth).map_err(stopped)?;
    write_words(&mut guest, out, &[depth])?;
    Ok(Answer::new(D3D_OK))
}
