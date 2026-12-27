//! 回して写す画素の受け渡し。

use super::*;

/// 向きを変える写しを、源の大きさ `under` を聞いた後から始める。
///
/// # 契約
/// - 拒む: 読みの置き場が大きすぎれば桁あふれ、取れなければ `OutOfMemory`
/// - 後: 始めの読み。読む行が無ければ S_OK @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Sizing, Size) -> Result<Reply, Halt>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, sizing: Sizing, under: Size) -> Result<Reply, Halt> {
    let Sizing { turner, words, out, stride } = sizing;
    let mut plan = Plan::new(turner.turn, turner.format, words, under);
    // 縦横を入れ替える向きは、WIC のビットマップなら源の矩形を一度に読む。
    if plan.way != Way::InPlace && super::super::source::locks(ctx, turner.source) {
        plan.way = Way::Whole;
    }
    let (_, size) = plan.room()?;
    let block = if plan.way == Way::InPlace { 0 } else { ctx.heap_alloc_zeroed(size)?.ok_or(Refusal::OutOfMemory)? };
    next(ctx, Copying { source: turner.source, plan, out, stride, block, done: 0 })
}

/// 次の読み。読み終えていれば置き場を返して S_OK。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか S_OK @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を返せなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying) -> Result<Reply, Halt>)]
pub(super) fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying) -> Result<Reply, Halt> {
    let Copying { source, plan, out, stride, block, done } = copying;
    let Some(piece) = plan.piece(done)? else {
        freed(ctx, block)?;
        return Ok(Reply::Return(S_OK));
    };
    let Piece { rect, .. } = piece;
    let (stride, size, to) = if plan.way == Way::InPlace {
        let row = u32::try_from(plan.format.row_bytes(rect.size.width)).map_err(|_| Refusal::ValueOverflow)?;
        (stride, row, Grid { at: out, stride }.row(plan.lands(Slab { done, rows: 1 })))
    } else {
        (piece.stride, piece.size, block)
    };
    let args = vec![Arg::Block(rect_bytes([rect.x, rect.y, rect.size.width, rect.size.height])), Arg::Value(stride), Arg::Value(size), Arg::Value(to)];
    asked(ctx, source, COPY_PIXELS, args, Step::Read(copying))
}

/// 読みの置き場を返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `Internal`
/// - 後: ブロックはヒープに戻る。0 は何もしない @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<(), Halt>)]
pub(super) fn freed(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32) -> Result<(), Halt> {
    if block == 0 { Ok(()) } else { Ok(ctx.heap_return(block, "向きの変換の置き場")?) }
}

/// 源の行を読んで戻った後: 向きを変えて呼んだ側の置き場へ写し、次を読む。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、それまでに写した行は残る
/// - 後: 次の読み @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying, u32) -> Result<Reply, Halt>)]
pub(super) fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, result: u32) -> Result<Reply, Halt> {
    let Some(piece) = copying.plan.piece(copying.done)? else { return Err(state("向きの変換の読み").into()) };
    if failed(result) {
        freed(ctx, copying.block)?;
        return Ok(Reply::Return(result));
    }
    if let Err(halt) = turned_out(ctx, copying, piece) {
        freed(ctx, copying.block)?;
        return Err(halt);
    }
    next(ctx, Copying { done: copying.plan.after(copying.done, piece), ..copying })
}

/// 読んだ `piece` を向きを変えて呼んだ側の置き場へ写す。
///
/// # 契約
/// - 拒む: 置き場を読み書きできなければ access violation
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Copying, Piece) -> Result<(), Halt>)]
pub(super) fn turned_out(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, piece: Piece) -> Result<(), Halt> {
    let Copying { plan, out, stride, block, done, .. } = copying;
    let Plan { turn, format, .. } = plan;
    let Size { width, height } = piece.rect.size;
    let row = super::super::source::row_len(format, width)?;
    if plan.way == Way::InPlace {
        if !turn.across() {
            return Ok(());
        }
        let at = Grid { at: out, stride }.row(plan.lands(Slab { done, rows: 1 }));
        let line = super::super::objects::read_many(ctx, Va::new(at), row)?;
        let mirrored = turn.pixels(format, Size { width, height: 1 }, &line);
        // 行はバイトごとに書く (1 画素が 1 バイトより小さい形式の端数のビットは 0 になる)。
        return write(ctx, Va::new(at), &mirrored);
    }
    let mut packed = Vec::new();
    let pieces = Grid { at: block, stride: piece.stride };
    for y in 0..height {
        packed.extend(super::super::objects::read_many(ctx, Va::new(pieces.row(y)), row)?);
    }
    let turned = turn.pixels(format, piece.rect.size, &packed);
    // 回した後は、幅が読んだ行の数、高さが読んだ幅。
    let wide = height;
    if wide == 0 {
        return Ok(());
    }
    let x = plan.lands(Slab { done, rows: height });
    for (line, y) in turned.chunks(super::super::source::row_len(format, wide)?.max(1)).zip(0_u32..) {
        put(ctx, format, Grid { at: out, stride }.row(y), (x, wide), line)?;
    }
    Ok(())
}

/// 詰めた行 `line` の `width` 画素を、番地 `at` の行の `x` 番目の画素から書く。ほかの画素のビットは変えない。
///
/// # 契約
/// - 拒む: 読み書きできなければ access violation
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, u32, (u32, u32), &[u8]) -> Result<(), Halt>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Format, at: u32, (x, width): (u32, u32), line: &[u8]) -> Result<(), Halt> {
    // 画素の始まりのバイトから、終わりの画素を含むバイトまで。
    let found = column(format, x);
    let skip = u32::try_from(found.byte).map_err(|_| Refusal::ValueOverflow)?;
    let at = Grid { at, stride: 0 }.shifted(skip).at;
    let end = super::super::source::row_len(format, found.span(width))?;
    let mut target = super::super::objects::read_many(ctx, Va::new(at), end)?;
    sake_image::paste_row(format, line, sake_image::Columns { x: found.inner, width }, &mut target).ok_or(state("向きを変えた行"))?;
    write(ctx, Va::new(at), &target)
}

/// 源の CopyPixels を呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 呼び出し @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn copied_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, rect: [u32; 4], (stride, size, out): (u32, u32, u32)) -> Result<Reply, Halt> {
    passed(ctx, source, COPY_PIXELS, vec![Arg::Block(rect_bytes(rect)), Arg::Value(stride), Arg::Value(size), Arg::Value(out)])
}

/// WICRect の四つの語のバイト。
///
/// # 契約
/// - 後: X・Y・Width・Height の順の 16 バイト @test(sake::guests wicguest::the_default_host_matches_windows)
pub(super) fn rect_bytes(words: [u32; 4]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}
