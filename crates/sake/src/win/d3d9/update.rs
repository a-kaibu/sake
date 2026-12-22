//! テクスチャの書き換えた所の記録と、IDirect3DDevice9::UpdateTexture。
//!
//! 実機 (guest/d3d9tex.golden): 作ったばかりのテクスチャは全体が書き換えた所。書くための Lock はその矩形を、GetDC は全体を、
//! AddDirtyRect は渡した矩形を足す。矩形は六つまで別々に覚え、七つ目 (同じ矩形でも数える)
//! からは全体を書き換えた所にする。UpdateTexture は書き換えた所だけを写し、写した先によらず
//! 記録を空にする。

use super::bits::lockable;
use super::image::{POOL_DEFAULT, POOL_SYSTEMMEM, Pixels, Shape, corner_offset};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// 別々に覚える矩形の数の限り。
const PARTS: usize = 6;

/// 書き換えた所。
#[derive(Debug, Default)]
pub(super) struct Dirty {
    /// 足した矩形。全体を書き換えたときも、面の全体の矩形を一つ持つ。
    parts: Vec<Rect<u32>>,
}

impl Dirty {
    /// 矩形 `part` だけを書き換えた記録。
    ///
    /// # 契約
    /// - 後: `part` だけを持つ記録
    ///
    /// 篩型で絞らない: 矩形はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Rect<u32>) -> Self)]
    pub(super) fn all(part: Rect<u32>) -> Self {
        Dirty { parts: vec![part] }
    }

    /// 大きさ `bounds` の面の矩形 `part` を足す。
    ///
    /// # 契約
    /// - 前: `part` は空でなく `bounds` の中 @caller
    /// - 後: 足した矩形が [`PARTS`] までなら、記録の表す画素は前の画素と `part` の画素。越えれば `bounds` の全て @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(added_rectangles_cover_their_union_until_there_are_too_many)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 座標はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Rect<u32>, Rect<u32>))]
    pub(super) fn add(&mut self, bounds: Rect<u32>, part: Rect<u32>) {
        if self.parts.len() < PARTS {
            self.parts.push(part);
        } else {
            self.parts.clear();
            self.parts.push(bounds);
        }
    }
}

/// IDirect3DTexture9::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない矩形なら `End`
/// - 後: NULL なら全体、面に収まる空でない矩形ならその矩形が書き換えた所に加わって D3D_OK、他の矩形は INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。テクスチャは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::AddDirtyRect";
    let shape = ctx.dll().texture(API, this)?.image(0).ok_or(state("段の無いテクスチャ"))?.shape;
    let part = if rect == 0 {
        shape.bounds()
    } else {
        let given: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
        let Some(part) = lockable(&given, shape.width, shape.height) else {
            return Ok(Reply::Return(INVALIDCALL));
        };
        part
    };
    ctx.dll_mut().texture_mut(API, this)?.dirty.add(shape.bounds(), part);
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::UpdateTexture — SYSTEMMEM のテクスチャの書き換えた所を DEFAULT のテクスチャへ写す。
///
/// # 契約
/// - 拒む: 装置でない、テクスチャでない、段が一つでないか大きさか形式の違う組、Lock か GetDC をしている組、読めない画素なら `End`
/// - 後: 元が SYSTEMMEM で先が DEFAULT なら、書き換えた所の画素を写して記録を空にし D3D_OK。他の置き場所なら INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
/// - 順序: 全て写してから記録を空にする
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::UpdateTexture";
    ctx.dll().device(API, this)?;
    let (source, target) = (ctx.dll().texture(API, from)?, ctx.dll().texture(API, to)?);
    let pools = (source.image(0).map(|image| image.shape.pool), target.image(0).map(|image| image.shape.pool));
    if pools != (Some(POOL_SYSTEMMEM), Some(POOL_DEFAULT)) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (Some(source), Some(target)) = (source.only_level(), target.only_level()) else {
        return Err(unsupported(API, D3d9Case::UpdateShape));
    };
    let shape = source.shape;
    if target.shape != (Shape { usage: target.shape.usage, pool: POOL_DEFAULT, ..shape }) {
        return Err(unsupported(API, D3d9Case::UpdateShape));
    }
    if !source.idle() || !target.idle() {
        return Err(unsupported(API, D3d9Case::UpdateHeld));
    }
    let base = source.memory().ok_or(state("SYSTEMMEM のテクスチャの画素がゲストのメモリに無い"))?;
    let dirty = std::mem::take(&mut ctx.dll_mut().texture_mut(API, from)?.dirty);
    for part in dirty.parts {
        copy_part(ctx, API, shape, base, to, part)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 形 `shape` の画素の矩形 `part` を、ゲストのメモリの `base` からテクスチャ `to` の一番大きい段へ写す。
///
/// # 契約
/// - 前: `to` の一番大きい段の大きさは `shape`、`part` はその中 @caller
/// - 拒む: 読めないか書けない画素なら `End`
/// - 後: `to` の `part` の画素は `base` の画素 @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Shape, Va, u32, Rect<u32>) -> Result<(), End>)]
fn copy_part(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, shape: Shape, base: Va, to: u32, part: Rect<u32>) -> Result<(), End> {
    let pitch = shape.pitch()?;
    let line = Shape { width: part.right.saturating_sub(part.left), height: 1, ..shape }.bytes()?;
    // 幅いっぱいの矩形は続きの一つの帯として写す。
    let (rows, line) = if line == pitch { (part.top..part.top.saturating_add(1), Shape { height: part.bottom.saturating_sub(part.top), ..shape }.bytes()?) } else { (part.top..part.bottom, line) };
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let image = d3d.texture_mut(api, to)?.image_mut(0).ok_or(state("段の無いテクスチャ"))?;
    for row in rows {
        let offset = corner_offset(Rect { top: row, ..part }, pitch).ok_or(state("写す行の位置"))?;
        let from = Va::new(base.get().checked_add(offset).ok_or(state("写す行の番地"))?);
        match &mut image.pixels {
            Pixels::Host(pixels) => {
                let start = host_len(offset);
                let line = pixels.get_mut(start..start.saturating_add(host_len(line))).ok_or(state("写す先の行"))?;
                abi::read_into(process, env, from, line).or_unsupported(api, D3d9Case::UnreadableArgs)?;
            }
            Pixels::Guest(into) => {
                let bytes = abi::read_vec(process, env, from, host_len(line)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
                let into = Va::new(into.get().checked_add(offset).ok_or(state("写す先の行の番地"))?);
                abi::write_bytes(process, env, into, &bytes).or_unsupported(api, D3d9Case::UnwritableOut)?;
            }
            Pixels::Depth => return Err(state("テクスチャの深度の画素")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Dirty, PARTS, Rect};

    /// 六つまでは足した矩形の画素の和、七つ目からは全体。
    #[test]
    fn added_rectangles_cover_their_union_until_there_are_too_many() {
        const SIDE: u32 = 8;
        let bounds = Rect { left: 0, top: 0, right: SIDE, bottom: SIDE };
        let given = [(0, 0, 2, 2), (1, 1, 4, 3), (0, 0, 2, 2), (5, 0, 6, 8), (7, 7, 8, 8), (0, 6, 3, 7), (2, 2, 3, 3), (4, 4, 5, 5)].map(|(left, top, right, bottom)| Rect { left, top, right, bottom });
        let mut dirty = Dirty::default();
        for (index, part) in given.iter().enumerate() {
            dirty.add(bounds, *part);
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let union = given.iter().take(index + 1).any(|part| part.contains(x, y));
                    assert_eq!(dirty.parts.iter().any(|part| part.contains(x, y)), union || index >= PARTS, "{index} ({x},{y})");
                }
            }
        }
    }
}
