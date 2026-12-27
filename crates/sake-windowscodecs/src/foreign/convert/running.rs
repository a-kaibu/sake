//! 変換した画素を行ごとに写す。

use super::*;

/// 聞き終えた後で変換器を作る。
///
/// # 契約
/// - 拒む: 変換の拒みは [`broke`]
/// - 後: 源の参照を三つ持つ変換器と S_OK @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`converter::converting`] の通り
pub(super) fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, size: Size, (from, to): (Format, Format), read: Option<&Palette>) -> Result<Reply, Halt> {
    let clear = clear_below(init.asked.threshold).ok_or(Refusal::InvalidArgument)?;
    let picked = if init.chosen == 0 { None } else { Some(palette_at(ctx, API, init.chosen)?) };
    dropped(ctx, init.chosen)?;
    let init = Init { chosen: 0, ..init };
    let order = Order { from, source: None, to, target: None, dither: Dither::None, clear: 0 };
    let built = if from == to {
        Converting::new(order).map_err(|refused| Halt::from(converter::refusal(refused))).map(|conversion| (Rc::new(conversion), Shown::Source(init.source)))
    } else {
        match converter::chosen_dither(from, to, init.asked) {
            Ok(dither) => converter::converting(ctx, API, init.source, converter::order_of(order, dither, clear), init.asked, (read, picked)),
            Err(refused) => Err(refused.into()),
        }
    };
    // JPEG の絵を違う形式へ変えるとき、Windows は流れを先頭から解読し直す。
    if from != to
        && source::streamed(ctx, init.source) == Some(Container::Jpeg)
        && let Some(scan) = frame::settle(ctx, API, init.source)?.scan.as_mut()
    {
        scan.rewind();
    }
    match built {
        Ok((conversion, palette)) => {
            let ready = Ready { source: init.source, kind: Kind::Filter, conversion, errors: Errors::default(), palette, outside: Some(size) };
            let next = Converter::Ready(ready);
            for held in next.holds() {
                crate::objects::retain(ctx, API, held)?;
            }
            kept(ctx, init.this, next, (init.source, converter::OUTSIDE_HOLDS), S_OK)
        }
        Err(halt) => broke(ctx, init, halt),
    }
}

/// ゲストの作った源の上の変換器の方法 `call` の答え。初期化していないか、WIC の物の上の変換器なら `None`。
///
/// # 契約
/// - 拒む: GetResolution は、変換があれば出力先の NULL が E_INVALIDARG。CopyPixels は [`Converter`] の拒み方
/// - 後: 大きさは初期化のときのもの。同じ形式なら他は源の方法そのもの @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(crate) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Option<Reply>, Halt> {
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, this)? else { return Ok(None) };
    let Some(size) = ready.outside else { return Ok(None) };
    let (source, from, to) = (ready.source, ready.conversion.from(), ready.conversion.to());
    let same = from == to;
    let reply = match call {
        Call::Size(width, height) => {
            told_size(ctx, size, width, height)?;
            Reply::Return(S_OK)
        }
        Call::PixelFormat(out) if same => passed(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Value(out.get())])?,
        Call::PixelFormat(out) => {
            given(out)?;
            write(ctx, out, &guid_of(to))?;
            Reply::Return(S_OK)
        }
        Call::Resolution(across, down) => {
            if !same {
                given(across)?;
                given(down)?;
            }
            passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])?
        }
        Call::Palette(palette) if same => passed(ctx, source, COPY_PALETTE, vec![Arg::Value(palette)])?,
        Call::Palette(_) => return Ok(None),
        Call::Pixels(rect, stride, bytes, out) if same => {
            given(Va::new(out))?;
            let rect = if rect.get() == 0 { Arg::Block(rect_bytes([0, 0, size.width, size.height])) } else { Arg::Value(rect.get()) };
            passed(ctx, source, COPY_PIXELS, vec![rect, Arg::Value(stride), Arg::Value(bytes), Arg::Value(out)])?
        }
        Call::Pixels(rect, stride, bytes, out) => begin(ctx, this, size, (rect, Buffer { stride, size: bytes }, out))?,
    };
    Ok(Some(reply))
}

/// 変換のある写しを始める。
///
/// # 契約
/// - 拒む: 置き場の NULL は E_INVALIDARG、負の幅か高さと、行の幅か大きさの足りないものは CopyPixels の規則の通り。置き場を取れなければ `OutOfMemory`
/// - 後: 始めの行の読み。読む行が無ければ S_OK @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, size: Size, (rect, buffer, out): (Va, Buffer, u32)) -> Result<Reply, Halt> {
    given(Va::new(out))?;
    let words = source::words_at(ctx, rect, size)?;
    let extent = extent(words)?;
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, this)? else { return Err(state("画素の形式の変換器").into()) };
    let (from, to) = (ready.conversion.from(), ready.conversion.to());
    let written = turned::bounded(to, extent, buffer.stride)?;
    wide_enough(written, buffer.stride)?;
    Lines { row: written, stride: buffer.stride, height: extent.height }.long_enough(buffer.size)?;
    if extent.height == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let [x, y, _, _] = words.map(i32::cast_unsigned);
    let lead = if ready.conversion.carries() { ready.conversion.lead(&ready.errors, y).absent(Absent::NotFound, y) } else { y };
    let source = ready.source;
    // ゲームの流れの PNG の絵は、ビットマップと同じに、要る行を一度に頼む (途中の失敗は、絵が揃った行だけを書いて S_OK を
    // 返す)。BMP の絵は 1 行ずつ頼む (途中の失敗はその行で止まり、前の行だけが変わって残る)。
    let at_once = source::locks(ctx, source) || source::streamed(ctx, source) == Some(Container::Png);
    let wanted = Wanted { y, height: extent.height, lead };
    let (row, room) = if at_once {
        let row = aligned(from, extent.width)?;
        (row, wanted.room(row).ok_or(Refusal::ValueOverflow)?)
    } else {
        let row = aligned(from, size.width)?;
        (row, row.max(aligned(from, extent.width)?))
    };
    let block = ctx.heap_alloc_zeroed(room)?.ok_or(Refusal::OutOfMemory)?;
    next(ctx, Run { this, at: (x, y), width: extent.width, out, stride: buffer.stride, block, row, down: lead, left: wanted.count(), at_once })
}

/// 4 バイトに揃えた 1 行のバイト数。
///
/// # 契約
/// - 拒む: 語に収まらなければ VALUEOVERFLOW
/// - 後: 4 の倍数 @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn aligned(format: Format, width: u32) -> Result<u32, Refusal> {
    u32::try_from(format.row_bytes(width).next_multiple_of(4)).map_err(|_| Refusal::ValueOverflow)
}

/// 次の行の読み。読み終えていれば置き場を返して S_OK。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか S_OK。頼んだ行より前の行は左の端から読む @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を返せなければ止まる
pub(super) fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run) -> Result<Reply, Halt> {
    if run.left == 0 {
        freed(ctx, run.block)?;
        return Ok(Reply::Return(S_OK));
    }
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
    let source = ready.source;
    let pull = run.pull();
    let rows = pull.count();
    let rect = rect_bytes([pull.start(), run.down, run.width, rows]);
    let block = Grid { at: run.block, stride: run.row };
    let args = vec![Arg::Block(rect), Arg::Value(run.row), Arg::Value(block.wrapped_area(rows)), Arg::Value(run.block)];
    asked(ctx, source, COPY_PIXELS, args, super::super::Step::Convert(Step::Row(run)))
}

/// 読みの置き場を返す。
///
/// # 契約
/// - 拒む: 置き場を返せなければ `End`
/// - 後: 返した @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn freed(ctx: &mut Ctx<'_, '_, Windowscodecs>, block: u32) -> Result<(), Halt> {
    Ok(ctx.heap_return(block, "変換器の置き場")?)
}

/// 源の行を読んで戻った後: 変えて呼んだ側の置き場へ写し、次を読む。
///
/// # 契約
/// - 拒む: 源の失敗はそのまま返し、それまでの行は残る。失敗でない別の答えは無視する
/// - 後: 次の読み @test(sake::guests wicguestconv::the_default_host_matches_windows)
pub(super) fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run, result: u32) -> Result<Reply, Halt> {
    if failed(result) {
        freed(ctx, run.block)?;
        return Ok(Reply::Return(result));
    }
    let pull = run.pull();
    let block = Grid { at: run.block, stride: run.row };
    for index in 0..pull.count() {
        converted_row(ctx, Run { block: block.row(index), down: pull.line(index).down, ..run })?;
    }
    let after = pull.advanced();
    next(ctx, Run { down: after.down, left: after.left, ..run })
}

/// 置き場の行 `run.block` を、絵の行 `run.down` として変えて写す。
///
/// # 契約
/// - 拒む: 置き場を読めないか呼んだ側の置き場へ書けなければ access violation
/// - 後: 頼んだ矩形の行は呼んだ側の置き場に書く。前の行は誤差だけを進める @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake::guests wicstackb::the_default_host_matches_windows)
pub(super) fn converted_row(ctx: &mut Ctx<'_, '_, Windowscodecs>, run: Run) -> Result<(), Halt> {
    let Object::Converter(Converter::Ready(ready)) = object(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
    let (conversion, mut errors) = (Rc::clone(&ready.conversion), if ready.conversion.carries() { ready.errors.clone() } else { Errors::default() });
    let (from, to) = (conversion.from(), conversion.to());
    let line = crate::objects::read_many(ctx, Va::new(run.block), source::row_len(from, run.width)?)?;
    let mut target = vec![0; source::row_len(to, run.width)?];
    let pull = run.pull();
    let early = pull.before();
    // 前の行は誤差を進めるだけで、書かない。
    let shown: &mut [u8] = if early { &mut [] } else { &mut target };
    conversion.row(&mut errors, sake_image::Run { x: pull.start(), y: run.down, width: run.width }, &line, shown);
    if conversion.carries() {
        let Object::Converter(Converter::Ready(ready)) = object_mut(ctx, API, run.this)? else { return Err(state("画素の形式の変換器").into()) };
        ready.errors = errors;
    }
    if !early {
        let at = pull.written(Grid { at: run.out, stride: run.stride });
        source::pasted(ctx, Va::new(at), &target, (to, run.width), false)?;
    }
    Ok(())
}
