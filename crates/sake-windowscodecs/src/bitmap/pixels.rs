//! ビットマップの画素の置き場と行の受け渡し。

use super::*;

/// ブロック `held` の行の並び。
///
/// # 契約
/// - 後: 同じ番地と行の幅 @test(sake::guests wicbitmap::the_default_host_matches_windows)
pub(super) const fn grid(held: Held) -> Grid {
    Grid { at: held.at, stride: held.stride }
}

/// 自分のブロックのビットマップの矩形を読む。遅れて写すものは先に写す。
///
/// # 契約
/// - 前: `rect` はビットマップに収まる空でない矩形 @caller
/// - 拒む: 書く据え付けの間は `AlreadyLocked`、遅れて写せなければその答え
/// - 後: 詰めた行の画素 @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(crate) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    bitmap.readable()?;
    let format = bitmap.format;
    let held = loaded(ctx, api, this)?;
    loads::bitmap(ctx)?;
    let row = source::row_len(format, rect.size.width)?;
    // 始まりの画素を含むバイトから、終わりの画素を含むバイトまでを読む。一画素が一バイトより小さければ、バイトの中の位置が残る。
    let first = column(format, rect.x);
    let across = u32::try_from(first.byte).map_err(|_| Refusal::ValueOverflow)?;
    let long = source::row_len(format, end_column(Rect { x: first.inner, ..rect }))?;
    let mut bytes = Vec::new();
    let from = grid(held).shifted(across);
    for y in lines(rect) {
        let line = read_many(ctx, Va::new(from.row(y)), long)?;
        let mut cut = vec![0; row];
        sake_image::copy_row(format, &line, sake_image::Columns { x: first.inner, width: rect.size.width }, &mut cut).ok_or(state("ビットマップの行"))?;
        bytes.append(&mut cut);
    }
    Ok(Rows { bytes, whole: first.aligned })
}

/// 自分のブロックの在りか。遅れて写すものは今写す。
///
/// # 契約
/// - 拒む: 源を読めなければその答えで、源を持ったまま残る。源を毎回読むビットマップは持ち主が先に分けるので `Internal`
/// - 後: 画素は自分のブロックにある @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Held, Halt>)]
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Held, Halt> {
    load(ctx, api, this)?;
    match bitmap_at(ctx, api, this)?.pixels {
        Pixels::Held(held) | Pixels::Section { held, .. } => Ok(held),
        Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => Err(state("ビットマップの画素").into()),
    }
}

/// 遅れて写すビットマップの画素・パレット・解像度を今写し、源の参照を返す。ほかのビットマップには何もしない。
///
/// # 契約
/// - 拒む: 源を読めなければその答えで、源を持ったまま残る
/// - 後: 遅れて写すものは残らない @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), Halt>)]
pub(crate) fn load(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    let Pixels::Pending(under) = bitmap.pixels else { return Ok(()) };
    let whole = bitmap.size.full();
    let copy = copied(ctx, api, under, whole)?;
    *bitmap_mut(ctx, api, this)? = copy;
    drop_reference(ctx, api, under)?;
    Ok(())
}

/// 源の矩形を写した新しいビットマップ (まだ物にしていない)。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: 源を読めなければその答え。索引の形式の源にパレットが無ければ `PaletteUnavailable`、画素を置けなければ `OutOfMemory`
/// - 後: 行の幅は 4 の倍数で、解像度は源のもの。パレットは索引の形式だけ写す @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Bitmap, Halt>)]
pub(crate) fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, rect: Rect) -> Result<Bitmap, Halt> {
    let facts = source::facts(ctx, api, under)?;
    let palette = carried(ctx, api, under)?;
    let read = source::rows(ctx, api, under, rect)?;
    let row = source::row_len(facts.format, rect.size.width)?;
    let pixels = Pixels::Held(placed(ctx, facts.format, rect.size)?);
    let bitmap = Bitmap { size: rect.size, format: facts.format, resolution: facts.resolution, palette, locks: Locks::Free, pixels };
    if let Pixels::Held(held) = bitmap.pixels {
        for (line, y) in read.bytes.chunks(row.max(1)).zip(0..) {
            write(ctx, Va::new(grid(held).row(y)), line)?;
        }
    }
    Ok(bitmap)
}

/// 源から引き継ぐパレット。
///
/// # 契約
/// - 拒む: 索引の形式の源にパレットが無ければ `PaletteUnavailable`
/// - 後: 索引の形式ならそのパレット、ほかの形式は `None` @test(sake::guests wicpalette::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Option<Palette>, Halt>)]
pub(crate) fn carried(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32) -> Result<Option<Palette>, Halt> {
    if matches!(source::facts(ctx, api, under)?.format, Format::Index(_)) { source::palette(ctx, api, under).map(Some) } else { Ok(None) }
}

/// 大きさ `size` の 0 の画素のブロック。
///
/// # 契約
/// - 拒む: 全体が 2^32 バイト以上なら `ValueOverflow`、ブロックを取れなければ `OutOfMemory`
/// - 後: 行の幅が 4 の倍数の 0 のブロック @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, Size) -> Result<Held, Halt>)]
pub(crate) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Format, size: Size) -> Result<Held, Halt> {
    let stride = aligned(format.row_bytes(size.width))?;
    held(ctx, stride, Grid { at: 0, stride }.area(size.height))
}

/// 行の幅 `stride` の、`bytes` バイトの 0 のブロック。
///
/// # 契約
/// - 拒む: 2^32 バイト以上なら `ValueOverflow`、ブロックを取れなければ `OutOfMemory`
/// - 後: 0 のブロック @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u64) -> Result<Held, Halt>)]
pub(super) fn held(ctx: &mut Ctx<'_, '_, Windowscodecs>, stride: u32, bytes: u64) -> Result<Held, Halt> {
    let bytes = u32::try_from(bytes).map_err(|_| Refusal::ValueOverflow)?;
    let at = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    Ok(Held { at, stride })
}

/// 消したビットマップのブロックを返す。
///
/// # 契約
/// - 拒む: 持っていたブロックが使っているブロックでなければ `Internal`
/// - 後: 自分のブロックはヒープに戻る @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープは使っていない番地に何もしない。止まるので続きは無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &Bitmap) -> Result<(), End>)]
pub(crate) fn discard(ctx: &mut Ctx<'_, '_, Windowscodecs>, bitmap: &Bitmap) -> Result<(), End> {
    match bitmap.pixels {
        Pixels::Held(held) => returned(ctx, held.at),
        Pixels::Section { view, .. } => needs::unmap(ctx, view),
        Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => Ok(()),
    }
}

/// 自分で取ったブロックを返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `Internal`
/// - 後: ブロックはヒープに戻る @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープは使っていない番地に何もしない。止まるので続きは無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<(), End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, at: u32) -> Result<(), End> {
    ctx.heap_return(at, "ビットマップのブロック")
}
