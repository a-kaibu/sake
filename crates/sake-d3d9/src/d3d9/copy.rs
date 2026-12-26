//! 面の画素を読む・写す・塗る: IDirect3DDevice9::UpdateSurface と ColorFill と、それらと他の方法の使う画素の写し。
//!
//! 実機 (guest/d3d9copy.golden): UpdateSurface は SYSTEMMEM の面から DEFAULT の面へ、形式が同じで、写す矩形も写した先の矩形も面の中に
//! 収まるときだけ写す。ColorFill は描く先にできる面と CreateOffscreenPlainSurface の DEFAULT の面だけを、視野に関わらず塗る。他の組は
//! D3DERR_INVALIDCALL で何も変えない。

use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{Color, ComObject};
use std::rc::Rc;

use kome::ProcessId;

use super::image::{Extent, POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, Pixels, Shape, Spot, get_words};
use super::object::Class;
use super::stretch::part_of;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_raster::geom::Rect;
use sake::win::{Env, state};

/// 写す元: ゲストのメモリの面の矩形。
#[derive(Clone, Copy, Debug)]
pub(super) struct Source {
    /// 面の形。
    pub(super) shape: Shape,
    /// 画素の先頭の番地。
    pub(super) base: Va,
    /// 写す矩形。
    pub(super) part: Rect<u32>,
}

/// 矩形の写しを続きの帯に分けたもの。帯は同じ長さで、上から順に並ぶ。
#[derive(Debug)]
pub(super) struct Strip {
    /// 帯ごとの、写す元の番地と、写した先の面の先頭からのバイト数。
    bands: Vec<(Va, u32)>,
    /// 帯一つのバイト数。
    line: u32,
}

impl Strip {
    /// 元 `source` の矩形を、形 `to` の面の `corner` (左と上) へ写す帯。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ `End`
    /// - 後: どちらの面でも幅いっぱいの矩形なら一つの帯、他は行ごと @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 矩形はどの値でも (収まらなければ拒む)
    pub(super) fn of(source: Source, to: Shape, corner: [u32; 2]) -> Result<Self, End> {
        let Source { shape, base, part } = source;
        let [width, height] = extent(part);
        let (pitch, into_pitch, line) = (shape.pitch()?, to.pitch()?, shape.line(width)?);
        let (side, _) = shape.cell();
        let lines = height.div_ceil(side);
        let (rows, line) = if line == pitch && line == into_pitch { (1, line.checked_mul(lines).ok_or(state("写すバイト数"))?) } else { (lines, line) };
        let [left, top] = corner;
        let mut bands = Vec::new();
        for row in 0..rows {
            let spot = |left: u32, top: u32, pitch: u32| {
                let top = top.checked_add(row.checked_mul(side)?)?;
                shape.offset(Rect { left, top, right: left, bottom: top }, pitch)
            };
            let offset = spot(part.left, part.top, pitch).ok_or(state("写す行の位置"))?;
            let into = spot(left, top, into_pitch).ok_or(state("写す先の行の位置"))?;
            bands.push((Va::new(base.get().checked_add(offset).ok_or(state("写す行の番地"))?), into));
        }
        Ok(Strip { bands, line })
    }

    /// 帯をゲストのメモリから、写した先の面の画素 `pixels` へ読む。
    ///
    /// # 契約
    /// - 前: `pixels` は [`Strip::of`] に渡した形の全ての画素 @caller
    /// - 拒む: 読めない画素なら `api` の `End`
    /// - 後: `pixels` の帯の画素は元の画素 @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows)
    /// - 変える: env, pixels
    /// - 失敗: 変えうる env, pixels — 帯を写す途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
    #[flux_rs::spec(fn(&Self, ProcessId, &mut Env, &str, &mut [u8]) -> Result<(), End>)]
    pub(super) fn read(&self, process: ProcessId, env: &mut Env<'_>, api: &'static str, pixels: &mut [u8]) -> Result<(), End> {
        for (from, into) in &self.bands {
            let start = host_len(*into);
            let line = pixels.get_mut(start..start.saturating_add(host_len(self.line))).ok_or(state("写す先の行"))?;
            abi::read_into(process, env, *from, line).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        }
        Ok(())
    }
}

/// 元 `source` の画素を、面 `to` の `corner` (左と上) からの同じ大きさの矩形へ写す。
///
/// # 契約
/// - 前: `source.part` は元の面の中、写した先の矩形は `to` の中 @caller
/// - 拒む: 読めないか書けない画素か、深度の面なら `End`
/// - 後: 写した先の矩形の画素は元の矩形の画素 @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Source, Spot, [u32; 2]) -> Result<(), End>)]
pub(super) fn copy_part(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, source: Source, to: Spot, corner: [u32; 2]) -> Result<(), End> {
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let image = to.image_mut(d3d, api)?;
    let shape = image.shape;
    let strip = Strip::of(source, shape, corner)?;
    match &mut image.pixels {
        Pixels::Host(drawing) => match shape.converted() {
            None => drawing.write(|pixels| strip.read(process, env, api, pixels)),
            Some(format) => {
                let mut raw = vec![0; host_len(shape.bytes()?)];
                strip.read(process, env, api, &mut raw)?;
                let ([left, top], [width, height]) = (corner, extent(source.part));
                let part = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
                drawing.write(|pixels| shape.unpack(format, &raw, part, pixels))
            }
        },
        Pixels::Guest(memory) => {
            for (from, into) in strip.bands {
                let bytes = abi::read_vec(process, env, from, host_len(strip.line)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
                let into = Va::new(memory.get().checked_add(into).ok_or(state("写す先の行の番地"))?);
                abi::write_bytes(process, env, into, &bytes).or_unsupported(api, D3d9Case::UnwritableOut)?;
            }
            Ok(())
        }
        Pixels::Depth(_) => Err(state("画素を写す先が深度の面")),
    }
}

/// 面 `spot` の今の画素と形。ゲストのメモリに在れば (動的なテクスチャ・MANAGED のテクスチャ・Lock できる面) 写す。
///
/// # 契約
/// - 拒む: 面かテクスチャでないか、読めない画素なら `api` の `End`。DEFAULT でも MANAGED でもないか、Lock か GetDC をしているか、深度の面なら `refused` の `End`
/// - 後: 今の画素の全て。前に渡した写しと同じ中身なら、その写しを分け持つ @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Spot, D3d9Case) -> Result<(Shape, Rc<Vec<u8>>), End>)]
pub(super) fn texels(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, spot: Spot, refused: D3d9Case) -> Result<(Shape, Rc<Vec<u8>>), End> {
    let image = spot.image(ctx.dll(), api)?;
    let shape = image.shape;
    if !image.idle() || !matches!(shape.pool, POOL_DEFAULT | POOL_MANAGED) {
        return Err(unsupported(api, refused));
    }
    let read = match image.memory() {
        None => None,
        Some(from) => Some(abi::read_vec(ctx.process(), ctx.env(), from, host_len(shape.bytes()?)).or_unsupported(api, D3d9Case::UnreadableArgs)?),
    };
    let image = spot.image_mut(ctx.dll_mut(), api)?;
    let texels = match read {
        None => image.pixels.host_mut().ok_or(unsupported(api, refused))?.pixels(),
        Some(read) => match &image.sent {
            Some(sent) if **sent == read => Rc::clone(sent),
            Some(_) | None => Rc::clone(image.sent.insert(Rc::new(read))),
        },
    };
    Ok((shape, texels))
}

/// 面 `to` の矩形 `place` に、`stride` バイトごとに行の始まる画素 `rows` を上から順に書く。
///
/// # 契約
/// - 前: `place` は `to` の中、`rows` は `place` の全ての行を持つ @caller
/// - 拒む: 書けない画素か、深度の面なら `End`
/// - 後: `place` の各行の画素は `rows` の同じ番の行の始めの画素 @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 画素はどの値でも (そのまま書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Rect<u32>, &[u8], u32) -> Result<(), End>)]
pub(super) fn paste(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, to: u32, place: Rect<u32>, rows: &[u8], stride: u32) -> Result<(), End> {
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let image = d3d.image_mut(api, to)?;
    let shape = image.shape;
    let [width, height] = extent(place);
    let pitch = shape.pitch()?;
    let line = host_len(shape.line(width)?);
    let start = shape.offset(place, pitch).ok_or(state("書く矩形の位置"))?;
    let rows = rows.chunks(host_len(stride).max(1)).take(host_len(height.div_ceil(shape.cell().0)));
    if let (Pixels::Host(drawing), Some(format)) = (&mut image.pixels, shape.converted()) {
        let mut raw = vec![0; host_len(shape.bytes()?)];
        lay_rows(raw.get_mut(host_len(start)..).ok_or(state("書く矩形が面の外"))?, pitch, rows, line);
        return drawing.write(|pixels| shape.unpack(format, &raw, place, pixels));
    }
    match &mut image.pixels {
        Pixels::Host(drawing) => drawing.write(|pixels| pixels.get_mut(host_len(start)..).map(|into| lay_rows(into, pitch, rows, line))).ok_or(state("書く矩形が面の外"))?,
        Pixels::Guest(base) => {
            let mut into = base.get().checked_add(start);
            for row in rows {
                let at = into.ok_or(state("書く行の番地"))?;
                abi::write_bytes(process, env, Va::new(at), row.get(..line).ok_or(state("書く行が矩形の幅より短い"))?).or_unsupported(api, D3d9Case::UnwritableOut)?;
                into = at.checked_add(pitch);
            }
        }
        Pixels::Depth(_) => return Err(state("書く先が深度の面")),
    }
    Ok(())
}

/// `rows` の各行の始めの `line` バイトを、`pitch` バイトごとに行の始まる `into` の行に上から書く。
///
/// # 契約
/// - 後: 両方の在る行だけ書く @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d9format::the_default_host_matches_windows)
/// - 変える: into
///
/// 篩型で絞らない: バイトはどの値でも (そのまま書くだけ)
fn lay_rows<'a>(into: &mut [u8], pitch: u32, rows: impl Iterator<Item = &'a [u8]>, line: usize) {
    for (into, row) in into.chunks_mut(host_len(pitch).max(1)).zip(rows) {
        if let (Some(into), Some(row)) = (into.get_mut(..line), row.get(..line)) {
            into.copy_from_slice(row);
        }
    }
}

/// 矩形 `part` の幅と高さ。
///
/// # 契約
/// - 後: 右と左、下と上の差 (裏返しなら 0) @kani(d3d9_copies_stay_inside)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
pub(super) const fn extent(part: Rect<u32>) -> [u32; 2] {
    [part.right.saturating_sub(part.left), part.bottom.saturating_sub(part.top)]
}

/// 大きさ `size` の矩形を置く左上 `corner` の、形 `shape` の面の中の位置。
///
/// # 契約
/// - 拒む: 左上が負か、右か下が面の外なら `None` @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 後: 同じ左上 @kani(d3d9_copies_stay_inside)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
pub(super) fn placed(corner: [i32; 2], size: [u32; 2], shape: Shape) -> Option<[u32; 2]> {
    let ([left, top], [width, height]) = (corner, size);
    let (left, top) = (u32::try_from(left).ok()?, u32::try_from(top).ok()?);
    let inside = left.checked_add(width)? <= shape.width && top.checked_add(height)? <= shape.height;
    inside.then_some([left, top])
}

/// IDirect3DDevice9::UpdateSurface — SYSTEMMEM の面の矩形を DEFAULT の面へ写す。
///
/// # 契約
/// - 拒む: 装置か面でない、読めない矩形か点、Lock か GetDC をしている面、読めないか書けない画素なら `End`
/// - 後: 冒頭の規則に合う組なら、`point` (NULL なら左上) からの矩形の画素が元の矩形の画素で D3D_OK。他は INVALIDCALL で何も変わらない @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn update_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, rect, to, point): (ComObject, ComObject, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::UpdateSurface";
    let (source, target) = ctx.dll().copied_images(API, this.0, (from, to))?;
    let (shape, into, idle, base) = (source.shape, target.shape, source.idle() && target.idle(), source.memory());
    if (shape.pool, into.pool) != (POOL_SYSTEMMEM, POOL_DEFAULT) || shape.format != into.format {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(part) = part_of(ctx, API, rect.get(), shape)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let corner = if point.get() == 0 { [0, 0] } else { get_words::<2>(ctx, API, point.get())?.map(u32::cast_signed) };
    let Some(corner) = placed(corner, extent(part), into) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let ([left, top], [width, height]) = (corner, extent(part));
    let placing = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
    if !shape.whole_blocks(part) || !into.whole_blocks(placing) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if !idle {
        return Err(unsupported(API, D3d9Case::CopyHeld));
    }
    let base = base.ok_or(state("SYSTEMMEM の面の画素がゲストのメモリに無い"))?;
    copy_part(ctx, API, Source { shape, base, part }, Spot::Surface(to.0), corner)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::ColorFill — 面の矩形を一つの色で塗る。
///
/// # 契約
/// - 拒む: 装置か面でない、深度の面、読めない矩形、Lock か GetDC をしている面、書けない画素なら `End`
/// - 後: 塗れる種類の面の、面の中の空でない矩形 (NULL なら全体) なら、その画素が `color` で D3D_OK。他は INVALIDCALL で何も変わらない @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject, Va, Color)) -> Result<Reply, End>)]
pub(super) fn color_fill(ctx: &mut Ctx<'_, '_, D3d9>, (this, surface, rect, color): (ComObject, ComObject, Va, Color)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::ColorFill";
    ctx.dll().device(API, this.0)?;
    match ctx.dll().class(API, surface.0)? {
        Class::Target | Class::Plain => {}
        Class::Depth => return Err(unsupported(API, D3d9Case::FillShape)),
        Class::Texture | Class::Memory => return Ok(Reply::Return(INVALIDCALL)),
    }
    let image = ctx.dll().image(API, surface.0)?;
    let (shape, idle) = (image.shape, image.idle());
    let Some(part) = part_of(ctx, API, rect.get(), shape)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !idle {
        return Err(unsupported(API, D3d9Case::CopyHeld));
    }
    match &mut ctx.dll_mut().image_mut(API, surface.0)?.pixels {
        Pixels::Host(drawing) => {
            drawing.fill(part, color.0);
            return Ok(Reply::Return(D3D_OK));
        }
        Pixels::Guest(_) => {}
        Pixels::Depth(_) => return Err(state("塗る面が深度の面")),
    }
    let [width, height] = extent(part);
    // 16 ビットの色は、色を段ごとに丸めた画素 (使わない桁はアルファ)。
    let pixel = shape.converted().map(|format| format.cleared(color.0)).absent_with(Absent::Declined, || color.0.to_le_bytes().to_vec());
    let line = pixel.repeat(host_len(width));
    paste(ctx, API, surface.0, part, &line.repeat(host_len(height)), shape.line(width)?)?;
    Ok(Reply::Return(D3D_OK))
}
