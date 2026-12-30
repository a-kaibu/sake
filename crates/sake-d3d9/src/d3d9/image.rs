//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC)、置き場所、Lock と GetDC。

use sake_d3d9_core::d3d9::sizes::Array;
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::{A1R5G5B5, A8R8G8B8, R5G6B5, X1R5G5B5, X8R8G8B8, lock_part};
use super::texture::Place;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use sake_gdi32::surface::{Depth, Layout};
use sake_gdi32::Dib;
use sake_raster::fixed3d::Format;
use sake_raster::geom::{Rect, Size};
use sake::win::state;
pub(super) use sake_d3d9_core::d3d9::surface::Shape;
pub(super) use sake_d3d9_core::d3d9::image::{Hold, Image, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Pixels};

mod types;

pub(in crate::d3d9) use types::*;


/// D3DLOCK_READONLY。
pub(super) const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_DISCARD。
const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
pub(super) const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;

/// Lock の旗を、測った組か確かめる。
pub(super) fn known_lock(api: &'static str, flags: u32) -> Result<(), End> {
    let plain = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0;
    if plain || flags == LOCK_DISCARD { Ok(()) } else { Err(unsupported(api, D3d9Case::LockFlags)) }
}

/// 面を Lock し、D3DLOCKED_RECT (行の幅と左上の画素の番地) を `out` に書く。
///
/// 実機 (guest/d3d9init.golden、guest/d3d9tex.golden): Lock か GetDC をした面をもう一度 Lock すると D3DERR_INVALIDCALL で何も
/// 書かず、Lock できない面は D3DERR_INVALIDCALL で 0 を二つ書く。書くための Lock は、テクスチャの一番大きい段の矩形を汚す。
///
/// # 契約
/// - 拒む: 面でない、Lock できる描く先の面、測っていない旗、左上が面の外の矩形、読めない矩形なら `End`
/// - 後: 書けない出力先ならアクセス違反の例外で、面は変わらない。D3D_OK なら面は Lock され、`out` は行の幅と `rect` の左上の画素の番地。READONLY も NO_DIRTY_UPDATE も無ければその矩形が汚れる。INVALIDCALL なら面は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 順序: `out` に書いてから Lock した印を付ける
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Spot, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn lock_image(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, spot: Spot, out: u32, rect: u32, flags: u32) -> Result<Reply, End> {
    let image = spot.image(ctx.dll(), api)?;
    if !image.idle() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(base) = image.memory() else {
        if image.lockable {
            return Err(unsupported(api, D3d9Case::LockTarget));
        }
        return Ok(Reply::after(put_or_raise(ctx, out, &[0, 0])?, Reply::Return(INVALIDCALL)));
    };
    known_lock(api, flags)?;
    let (shape, pitch) = (image.shape, image.shape.pitch()?);
    let (corner, part) = if rect == 0 {
        (0, shape.bounds())
    } else {
        let part: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        let inside = lock_part(&part, Size { width: shape.width, height: shape.height }).ok_or(unsupported(api, D3d9Case::LockOutside))?;
        (shape.offset(inside, pitch).ok_or(state("Lock の左上の画素の位置"))?, inside)
    };
    let bits = Array { base: base.get(), stride: 1 }.at(corner).ok_or(state("Lock の左上の画素の番地"))?;
    if let Err(raised) = put_or_raise(ctx, out, &[pitch, bits])? {
        return Ok(raised);
    }
    spot.image_mut(ctx.dll_mut(), api)?.hold = Hold::Locked;
    if flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) == 0 {
        spot.soil(ctx.dll_mut(), api, part)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 面の Lock を解く。Lock していなくても D3D_OK。貸した DC は変わらない。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut D3d9, &str, Spot) -> Result<u32, End>)]
pub(super) fn unlock_image(d3d: &mut D3d9, api: &'static str, spot: Spot) -> Result<u32, End> {
    let image = spot.image_mut(d3d, api)?;
    if matches!(image.hold, Hold::Locked) {
        image.hold = Hold::Free;
    }
    Ok(D3D_OK)
}

/// 面 `this` の画素を描く先にする DC を作り、ハンドルを `out` に書く。
///
/// 実機 (guest/d3d9tex.golden): Lock か GetDC をしている面と Lock できない面は D3DERR_INVALIDCALL で何も書かない。最後の
/// エラーは変わらない。テクスチャの面なら全体が汚れる。GDI の描いた画素の 4 バイト目は 0 になる。
///
/// # 契約
/// - 拒む: 面でない、Lock できる描く先の面、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: D3D_OK なら面は DC を貸し、`out` はそのハンドル。INVALIDCALL なら何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn lend_dc(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, out: u32) -> Result<u32, End> {
    let image = ctx.dll().image(api, this)?;
    if image.lockable {
        return Err(unsupported(api, D3d9Case::LockTarget));
    }
    let (Some(bits), true) = (image.memory(), image.idle()) else {
        return Ok(INVALIDCALL);
    };
    let shape = image.shape;
    // 16 ビットの色は R5G6B5・X1R5G5B5・A1R5G5B5 だけが DC を貸す (guest/d3d9format.golden)。
    let depth = match shape.format {
        R5G6B5 => Depth::Rgb565,
        X1R5G5B5 | A1R5G5B5 => Depth::Rgb555,
        _ if shape.converted().is_some() => return Ok(INVALIDCALL),
        _ => Depth::Rgb32,
    };
    let layout = Layout::borrowed(Size { width: shape.width, height: shape.height }, depth, shape.pitch()?).ok_or(state("面の DC の並び"))?;
    let lent = super::needs::surface_dc(ctx, Dib { bits, mapped: shape.bytes()?, layout, palette: Vec::new() })?;
    let handle = lent.handle();
    ctx.dll_mut().image_mut(api, this)?.hold = Hold::Dc(lent);
    Spot::Surface(this).soil(ctx.dll_mut(), api, shape.bounds())?;
    put_words(ctx, api, out, &[handle])?;
    Ok(D3D_OK)
}

/// 面 `this` の貸した DC `hdc` を返す。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: `hdc` が貸している DC なら消えて D3D_OK、他は INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn return_dc(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, hdc: u32) -> Result<u32, End> {
    let hold = &mut ctx.dll_mut().image_mut(api, this)?.hold;
    if !matches!(hold, Hold::Dc(lent) if lent.handle() == hdc) {
        return Ok(INVALIDCALL);
    }
    if let Hold::Dc(lent) = std::mem::take(hold) {
        super::needs::drop_surface_dc(ctx, &lent);
    }
    Ok(D3D_OK)
}

/// Lock する・写す相手。
#[derive(Clone, Copy, Debug)]
pub(super) enum Spot {
    /// 面のオブジェクト。
    Surface(u32),
    /// テクスチャのオブジェクトと、在ることを確かめた段の場所。
    Level(u32, Place),
}

impl Spot {
    /// 相手の中身。
    pub(super) fn image<'a>(self, d3d: &'a D3d9, api: &'static str) -> Result<&'a Image, End> {
        match self {
            Spot::Surface(this) => d3d.image(api, this),
            Spot::Level(this, place) => d3d.texture(api, this)?.image(place).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }

    /// [`Spot::image`] の書き換えられる形。
    pub(super) fn image_mut<'a>(self, d3d: &'a mut D3d9, api: &'static str) -> Result<&'a mut Image, End> {
        match self {
            Spot::Surface(this) => d3d.image_mut(api, this),
            Spot::Level(this, place) => d3d.texture_mut(api, this)?.image_mut(place).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }

    /// 相手がテクスチャの一番大きい段なら、矩形 `part` を汚す (IDirect3DDevice9::UpdateTexture が写す所)。
    ///
    /// # 契約
    /// - 拒む: 面かテクスチャでなければ `End`
    /// - 後: テクスチャの一番大きい段なら `part` が汚れ、他は何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut D3d9, &str, Rect<u32>) -> Result<(), End>)]
    fn soil(self, d3d: &mut D3d9, api: &'static str, part: Rect<u32>) -> Result<(), End> {
        let texture = match self {
            Spot::Level(this, Place { face, level: 0 }) => Some((this, face)),
            Spot::Level(_, _) => None,
            Spot::Surface(this) => d3d.largest_level(api, this)?,
        };
        if let Some((texture, face)) = texture {
            d3d.texture_mut(api, texture)?.soil(face, part).ok_or(state("段の無いテクスチャ"))?;
        }
        Ok(())
    }
}

/// 語 `words` を番地 `out` に小さい端で書く。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn put_words(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, D3d9Case::UnwritableOut)
}

/// 語 `words` を番地 `out` に小さい端で書く。書けなければ、実機と同じアクセス違反の例外にする。
///
/// # 契約
/// - 拒む: ホストが止めれば `End`
/// - 後: `out` からの全ての語。書けない番地なら呼び出したスレッドの例外の答え @test(sake::guests d3d9bind::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, &[u32]) -> Result<Result<(), Reply>, End>)]
pub(super) fn put_or_raise(ctx: &mut Ctx<'_, '_, D3d9>, out: u32, words: &[u32]) -> Result<Result<(), Reply>, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let at = ctx.at();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_raise(at)
}

/// 番地 `from` の `N` 語。読めなければ、実機と同じアクセス違反の例外にする。
///
/// # 契約
/// - 拒む: ホストが止めれば `End`
/// - 後: `from` からの `N` 語。読めない番地なら呼び出したスレッドの例外の答え @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32) -> Result<Result<[u32; N], Reply>, End>)]
pub(super) fn get_or_raise<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, from: u32) -> Result<Result<[u32; N], Reply>, End> {
    let at = ctx.at();
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_raise(at)
}

/// 番地 `from` の `N` 語。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn get_words<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, from: u32) -> Result<[u32; N], End> {
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_unsupported(api, D3d9Case::UnreadableArgs)
}

/// 描く先 `target` の画素を SYSTEMMEM の面 `memory` に写す (GetRenderTargetData)。
///
/// # 契約
/// - 拒む: 面でない、形式と大きさの同じ X8R8G8B8 か A8R8G8B8 の Lock できない面から Lock していない SYSTEMMEM の面への写しでない、または書けなければ `End`
/// - 後: `memory` の画素は `target` の画素 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn copy_to_memory(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, target: u32, memory: u32) -> Result<(), End> {
    let into = ctx.dll().image(api, memory)?;
    let (shape, base, idle) = (into.shape, into.memory(), into.idle());
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let from = d3d.image_mut(api, target)?;
    let alike = matches!(shape.format, X8R8G8B8 | A8R8G8B8) && from.shape == Shape { usage: from.shape.usage, pool: POOL_DEFAULT, ..shape } && shape.pool == POOL_SYSTEMMEM;
    let (Pixels::Host(drawing), Some(base), true, true) = (&mut from.pixels, base, alike, idle) else {
        return Err(unsupported(api, D3d9Case::CopyShape));
    };
    abi::write_bytes(process, env, base, &drawing.pixels()).or_unsupported(api, D3d9Case::UnwritableOut)
}

/// CPU が Lock できない色の面 (画素は 0)。
///
/// # 契約
/// - 拒む: 面の大きさを扱えなければ `End`
/// - 後: [`Image::hosted`] の面 @test(sake::guests d3d9chain::the_default_host_matches_windows)
pub(super) fn hosted(shape: Shape) -> Result<Image, End> {
    Image::hosted(shape).ok_or(state("CPU が Lock できない面の大きさ"))
}
