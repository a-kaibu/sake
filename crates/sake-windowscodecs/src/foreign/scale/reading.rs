//! 縮尺を変えた画素の写し。

use super::*;
use sake_windowscodecs_core::scaling::native;

/// 物を消すときに参照を返すポインタを、返す順に。
///
/// # 契約
/// - 後: 源、持っていれば写しのインターフェイス @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(crate) fn held(scaled: &Scaled) -> Vec<u32> {
    let transform = (scaled.transform != 0).then_some(scaled.transform);
    core::iter::once(scaled.source).chain(transform).collect()
}

/// 大きさと形式。
///
/// # 契約
/// - 後: 頼まれた大きさと、答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(crate) fn shown(scaled: &Scaled) -> (Size, Format) {
    (scaled.scaler.size(), scaled.scaler.format())
}

/// CopyPixels を始める: 引数を確かめ、読む行があれば一行目を読む。
///
/// # 契約
/// - 拒む: 出力先の NULL と絵からはみ出す矩形は E_INVALIDARG、行の幅と大きさの足りない置き場は [`Buffer::holds`] の答え、矩形を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか、読まずに作った画素 @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(crate) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: u32) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object(ctx, COPY, this)? else { return Err(state("大きさの変換").into()) };
    if scaled.broken {
        return Err(unsupported(COPY, WindowscodecsCase::BrokenScaler).into());
    }
    let (size, format) = shown(scaled);
    crate::objects::given(Va::new(out))?;
    let words = words_at(ctx, rect, size)?;
    let shown = clipped(words, size)?;
    buffer.holds(format, shown.size)?;
    let reading = Reading { this, words, out, stride: buffer.stride, block: 0, done: 0 };
    next(ctx, reading)
}

/// 次に読む源の行と、その読み方。
pub(super) struct Row {
    /// 計算。
    pub(super) scaler: Rc<Scaler>,
    /// 源。
    pub(super) source: u32,
    /// 源の写しのインターフェイス (無ければ 0)。
    pub(super) transform: u32,
    /// 読む矩形。
    pub(super) at: Rect,
    /// 聞く行の幅 (大きさも同じ)。
    pub(super) len: u32,
    /// 読みの置き場の行の間隔。
    pub(super) step: u32,
    /// この写しで読む行の数。
    pub(super) count: usize,
}

/// `reading` で次に読む行。読み終えていれば `None`。
///
/// # 契約
/// - 拒む: 大きさの変換でなければ `Internal`、大きすぎる行は桁あふれ
/// - 後: 何も変えない @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn row(ctx: &Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Option<Row>, Halt> {
    let Object::GuestScaler(scaled) = object(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, source, transform) = (Rc::clone(&scaled.scaler), scaled.source, scaled.transform);
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &scaled.held).ok_or(Refusal::InvalidArgument)?;
    let reads = part.reads();
    let Some(at) = usize::try_from(reading.done).ok().and_then(|done| reads.get(done)).copied() else { return Ok(None) };
    let (len, step) = span(&scaler, at)?;
    let count = reads.len();
    drop(part);
    Ok(Some(Row { scaler, source, transform, at, len, step, count }))
}

/// 次に読む行を読むか、読み終えていれば画素を作る。
///
/// # 契約
/// - 拒む: 読みの置き場が大きすぎれば桁あふれ、取れなければ `OutOfMemory`
/// - 後: 源の CopyPixels の呼び出しか、S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Reply, Halt> {
    let Some(Row { source, transform, at, len, step, count, .. }) = row(ctx, reading)? else { return finished(ctx, reading, S_OK) };
    let block = if reading.block == 0 {
        let count = u32::try_from(count).map_err(|_| Refusal::ValueOverflow)?;
        let bytes = Grid { at: 0, stride: step }.size(count).ok_or(Refusal::ValueOverflow)?;
        ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?
    } else {
        reading.block
    };
    let reading = Reading { block, ..reading };
    if transform != 0 {
        return formatted(ctx, source, Step::Line(reading));
    }
    let line = Grid { at: block, stride: step }.row(reading.done);
    let args = vec![Arg::Block(rect_bytes([at.x, at.y, at.size.width, at.size.height])), Arg::Value(len), Arg::Value(len), Arg::Value(line)];
    asked(ctx, source, COPY_PIXELS, args, super::super::Step::Scale(Step::Read(reading)))
}

/// 源の行の矩形 `at` を聞く行の幅 (大きさも同じ) と、読みの置き場の行の間隔。
///
/// # 契約
/// - 拒む: 大きすぎれば桁あふれ
/// - 後: 8 ビットの青緑赤と灰色は左端から源の右端まで、他は源の一行を 4 の倍数にしたもの @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn span(scaler: &Scaler, at: Rect) -> Result<(u32, u32), Halt> {
    let from = scaler.source_size();
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(from.width))?;
    if !native(format) {
        return Ok((step, step));
    }
    let len = u32::try_from(row_len(format, to_right(from, at))?).map_err(|_| Refusal::ValueOverflow)?;
    Ok((len, step))
}

/// 形式を聞いた後で、写しのインターフェイスの CopyPixels で一行を読む。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: 呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn turned_line(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let Some(Row { scaler, transform, at, len, step, .. }) = row(ctx, reading)? else { return Err(state("大きさの変換の行").into()) };
    let line = Grid { at: reading.block, stride: step }.row(reading.done);
    let Some(format) = contents.first() else { return Err(state("GetPixelFormat に渡した場所").into()) };
    let from = scaler.source_size();
    let args = vec![
        Arg::Block(rect_bytes([at.x, at.y, at.size.width, at.size.height])),
        Arg::Value(from.width),
        Arg::Value(from.height),
        Arg::Block(format.clone()),
        Arg::Value(0),
        Arg::Value(len),
        Arg::Value(len),
        Arg::Value(line),
    ];
    asked(ctx, transform, TURNED_COPY, args, super::super::Step::Scale(Step::Read(reading)))
}

/// 一行を読んで戻った続き。
///
/// # 契約
/// - 後: 失敗の答えはそのまま返し、読めた行だけを残す。成功なら次の行 @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    if failed(result) {
        return finished(ctx, reading, result);
    }
    next(ctx, Reading { done: reading.done.saturating_add(1), ..reading })
}

/// 読んだ行から画素を作って書き、読みの置き場を返す。源が断っていれば、読めた行で作り終える出力の行だけを書く。
///
/// # 契約
/// - 拒む: 読み書きできなければ access violation の答え
/// - 後: 答え `result` @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object_mut(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, mut held) = (Rc::clone(&scaled.scaler), std::mem::take(&mut scaled.held));
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &held).ok_or(Refusal::InvalidArgument)?;
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(scaler.source_size().width))?;
    let mut lines = Vec::new();
    let held_rows = Grid { at: reading.block, stride: step };
    for (at, y) in part.reads().iter().zip(0..reading.done) {
        let row = row_len(format, at.size.width)?;
        lines.push(read_many(ctx, Va::new(held_rows.row(y)), row)?);
    }
    if reading.block != 0 {
        ctx.heap_return(reading.block, "大きさの変換の置き場")?;
    }
    let done = if failed(result) { part.completed(lines.len()) } else { rect.size.height };
    let bytes = if done == 0 {
        Vec::new()
    } else {
        let shown = Rect { size: Size { height: done, ..rect.size }, ..rect };
        scaler.part(shown, &held).ok_or(Refusal::InvalidArgument)?.pixels(&mut held, lines)
    };
    let Object::GuestScaler(scaled) = object_mut(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    if failed(result) {
        // 源が断った写しの後は、何も使い回さない。行の途中で断られたら、次の写しは止まる。
        scaled.broken = reading.done != 0;
    } else {
        scaled.held = held;
    }
    let answered = scaler.format();
    let row = row_len(answered, rect.size.width)?;
    let shown = Grid { at: reading.out, stride: reading.stride };
    for (line, y) in bytes.chunks(row.max(1)).zip(0_u32..) {
        pasted(ctx, Va::new(shown.row(y)), line, (answered, rect.size.width), false)?;
    }
    Ok(Reply::Return(result))
}
