//! IDirect3DVolumeTexture9 と IDirect3DVolume9: 作ること、箱の Lock、書き換えた所と UpdateTexture。
//!
//! 実機 (guest/d3d9volume.golden): 使い道は無しと動的だけで、形式 0 と深度の形式は作れない。段は幅・高さ・奥行きのどれも半分にし、
//! 一番長い辺が 1 になるまで並べる。DXT は幅と高さが 4 の倍数で、奥行きはいくつでもよい。Lock は D3DLOCKED_BOX (行の幅、一枚の
//! バイト数、左上手前の画素の番地) を書く。動的でない DEFAULT の段は三つの 0 を書いて D3DERR_INVALIDCALL。Lock していない段の
//! UnlockBox も D3DERR_INVALIDCALL。書き換えた所は一番大きい段の直方体を面の矩形と同じ数え方で覚え、UpdateTexture は下の段に
//! 縮めて写す。

use sake_d3d9_core::d3d9::sizes::Array;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number};

use sake_d3d9_core::d3d9::surface::{Cuboid, Shape};
use super::texture::{Form, Numbers, Place, Request, create, give_level};
use super::D3d9;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use crate::d3d9::cases::D3d9Case;
use sake::win::state;

/// IDirect3DDevice9::CreateVolumeTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しい立体のテクスチャ @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_volume_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, depth, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: depth.0 };
    create(ctx, "IDirect3DDevice9::CreateVolumeTexture", this.0, Request { form: Form::Volume, shape, levels: levels.0 }, [out.get(), shared.get()])
}

/// IDirect3DVolumeTexture9::GetVolumeLevel。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 段 `level` の [`give_level`] @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 段のオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume_level(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DVolumeTexture9::GetVolumeLevel", this.0, Place::of(Numbers { face: 0, level: level.0 }), out.get())
}

/// 段の形 `shape` の画素の先頭 `from` から `to` へ、直方体 `part` の塊の行を写す。
///
/// # 契約
/// - 前: `from` と `to` はこの形の段の画素の先頭 @caller
/// - 拒む: 読めないか書けない画素なら `api` の `End`
/// - 後: 直方体の画素は元の画素で、他は変わらない @test(sake::guests d3d9volume::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Shape, Cuboid, (Va, Va)) -> Result<(), End>)]
fn copy_box(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, shape: Shape, part: Cuboid, (from, to): (Va, Va)) -> Result<(), End> {
    let outside = || state("写す直方体の位置");
    let (rows, line) = shape.box_rows(part).ok_or_else(outside)?;
    for at in rows {
        let source = Va::new(Array { base: from.get(), stride: 1 }.at(at).ok_or_else(outside)?);
        let target = Va::new(Array { base: to.get(), stride: 1 }.at(at).ok_or_else(outside)?);
        let bytes = abi::read_vec(ctx.process(), ctx.env(), source, host_len(line)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        abi::write_bytes(ctx.process(), ctx.env(), target, &bytes).or_unsupported(api, D3d9Case::UnwritableOut)?;
    }
    Ok(())
}

/// 立体のテクスチャの組 `(from, to)` の UpdateTexture。段の形は `shapes`。
///
/// # 契約
/// - 前: 二つは段の形の同じ立体のテクスチャで、どの段も貸していない @caller
/// - 拒む: 画素が読めないか書けなければ `api` の `End`
/// - 後: 元の書き換えた直方体を下の段に縮めた所まで全ての段に写し、記録は空 @test(sake::guests d3d9volume::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, (u32, u32), &[Shape]) -> Result<(), End>)]
pub(super) fn update(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, (from, to): (u32, u32), shapes: &[Shape]) -> Result<(), End> {
    for part in ctx.dll_mut().texture_mut(api, from)?.take_boxes() {
        for (shape, level) in shapes.iter().zip(0..) {
            let place = Place { face: 0, level: host_len(level) };
            let base = |texture| ctx.dll().texture(api, texture)?.image(place).and_then(super::image::Image::memory).ok_or(state("立体の段の画素がゲストのメモリに無い"));
            let memory = (base(from)?, base(to)?);
            copy_box(ctx, api, *shape, part.lowered(level, *shape), memory)?;
        }
    }
    Ok(())
}
