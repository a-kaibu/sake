//! ゲストの作った源の上の大きさの変換の CopyPixels。
//! 源を一行ずつ読む。行の幅と大きさは、8 ビットの青緑赤と灰色の形式は読む左端から源の右端まで、他は源の一行を 4 の倍数にしたもの。
//! 途中で断られたら、作り終えた出力の行だけを書く。初めの行で断られた後は何も使い回さない。二行目より後で断られた後に Windows が
//! 残す行は補間ごとに違い、測れていないので、次の CopyPixels は止まる。源が写しのインターフェイスに答えた物は、行ごとに形式を
//! 聞いて、そのインターフェイスの CopyPixels で読む。
//!
//! 全て Windows 実機 (guest/wicguestscale.golden・guest/wicshrunk.golden) で測った。

use std::rc::Rc;

use sake_core::end::Broken;
use sake_image::{Rect, Scaler};
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::direct::TURNED_COPY;
use super::guest::Stepped;
use crate::guestly::rect_block;
use crate::guestly::called;
use super::{Next, State, Wanted, pasted, row_len};
use crate::answering::{Stop, given, settled};
use crate::buffer::aligned;
use crate::cases::WindowscodecsCase;
use crate::foreign::Scaled;
use crate::grid::{Grid, to_right};
use crate::guestly::{failed, words_at};
use crate::object::Object;
use crate::rect::clipped;
use crate::refusal::Refusal;
use crate::scaling::native;
use crate::source::Buffer;

/// IWICBitmapSource の GetPixelFormat の表の番号。
const GET_PIXEL_FORMAT: u32 = 4;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 大きさの変換。
    pub this: u32,
    /// 写す矩形の語。
    pub words: [i32; 4],
    /// 呼んだ側の置き場。
    pub out: u32,
    /// 呼んだ側の行の幅。
    pub stride: u32,
    /// 源の行を読むブロック。
    pub block: u32,
    /// 読んだ行の数。
    pub done: u32,
}

/// 呼んだ側の引数。
pub(super) struct Asked {
    /// 大きさの変換。
    pub this: u32,
    /// 矩形の番地。
    pub rect: Va,
    /// 置き場の形。
    pub buffer: Buffer,
    /// 置き場。
    pub out: u32,
}

/// 大きさの変換の中身。
fn scaled<'a>(state: &'a mut State<'_>, this: u32) -> Result<&'a mut Scaled, Halt> {
    match state.objects.kind_mut(this) {
        Some(Object::GuestScaler(scaled)) => Ok(scaled),
        _ => Err(Halt::Broken(Broken::State("大きさの変換"))),
    }
}

/// 引数を確かめ、読む行があれば一行目を読む。
pub(super) fn started(state: &mut State<'_>, asked: Asked) -> Stepped {
    let Asked { this, rect, buffer, out } = asked;
    let found = scaled(state, this)?;
    if found.broken {
        return Err(Halt::Refused(WindowscodecsCase::BrokenScaler.into()).into());
    }
    let (size, format) = (found.scaler.size(), found.scaler.format());
    given(out)?;
    let words = if rect.get() == 0 { [0, 0, size.width.cast_signed(), size.height.cast_signed()] } else { words_at(&mut state.guest, rect)? };
    let shown = clipped(words, size)?;
    buffer.holds(format, shown.size)?;
    next(state, Reading { this, words, out, stride: buffer.stride, block: 0, done: 0 })
}

/// 次に読む源の行と、その読み方。
struct Row {
    /// 計算。
    scaler: Rc<Scaler>,
    /// 源。
    source: u32,
    /// 源の写しのインターフェイス (無ければ 0)。
    transform: u32,
    /// 読む矩形。
    at: Rect,
    /// 聞く行の幅 (大きさも同じ)。
    len: u32,
    /// 読みの置き場の行の間隔。
    step: u32,
    /// この写しで読む行の数。
    count: usize,
}

/// `reading` で次に読む行。読み終えていれば `None`。
fn row(state: &mut State<'_>, reading: Reading) -> Result<Option<Row>, Stop> {
    let found = scaled(state, reading.this)?;
    let (scaler, source, transform) = (Rc::clone(&found.scaler), found.source, found.transform);
    let rect = clipped(reading.words, scaler.size())?;
    let reads = scaler.part(rect, &found.held).ok_or(Refusal::InvalidArgument)?.reads();
    let Some(at) = usize::try_from(reading.done).ok().and_then(|done| reads.get(done)).copied() else { return Ok(None) };
    let (len, step) = span(&scaler, at)?;
    Ok(Some(Row { scaler, source, transform, at, len, step, count: reads.len() }))
}

/// 源の行の矩形 `at` を聞く行の幅 (大きさも同じ) と、読みの置き場の行の間隔。
fn span(scaler: &Scaler, at: Rect) -> Result<(u32, u32), Refusal> {
    let from = scaler.source_size();
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(from.width))?;
    if !native(format) {
        return Ok((step, step));
    }
    let len = u32::try_from(row_len(format, to_right(from, at))?).map_err(|_| Refusal::ValueOverflow)?;
    Ok((len, step))
}

/// 次に読む行を読むか、読み終えていれば画素を作る。
fn next(state: &mut State<'_>, reading: Reading) -> Stepped {
    let Some(found) = row(state, reading)? else { return Ok(Step::Ask(Wanted::Scale { reading, result: 0 }, Next::Finished)) };
    if reading.block == 0 {
        let count = u32::try_from(found.count).map_err(|_| Refusal::ValueOverflow)?;
        let bytes = Grid { at: 0, stride: found.step }.size(count).ok_or(Refusal::ValueOverflow)?;
        return Ok(Step::Ask(Wanted::Alloc(bytes), Next::Reserved(reading)));
    }
    read(state, reading, &found)
}

/// 読みの置き場を取った後。
pub(super) fn reserved(state: &mut State<'_>, reading: Reading, block: Option<u32>) -> Stepped {
    let reading = Reading { block: block.ok_or(Refusal::OutOfMemory)?, ..reading };
    let found = row(state, reading)?.ok_or(Halt::Broken(Broken::State("大きさの変換の行")))?;
    read(state, reading, &found)
}

/// 一行を読む。写しのインターフェイスを持てば、先に形式を聞く。
fn read(state: &mut State<'_>, reading: Reading, found: &Row) -> Stepped {
    if found.transform != 0 {
        return called(&mut state.guest, (found.source, state.word), GET_PIXEL_FORMAT, vec![Argument::Block(vec![0; 16])], Next::LineFormat(reading));
    }
    let line = Grid { at: reading.block, stride: found.step }.row(reading.done);
    let at = found.at;
    let args = vec![rect_block([at.x, at.y, at.size.width, at.size.height]), Argument::Value(found.len), Argument::Value(found.len), Argument::Value(line)];
    called(&mut state.guest, (found.source, state.word), COPY_PIXELS, args, Next::Line(reading))
}

/// 形式を聞いた後で、写しのインターフェイスの CopyPixels で一行を読む。
pub(super) fn line_formatted(state: &mut State<'_>, reading: Reading, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(finished(reading, returned.value));
    }
    let found = row(state, reading)?.ok_or(Halt::Broken(Broken::State("大きさの変換の行")))?;
    let Row { scaler, transform, at, len, step, .. } = found;
    let line = Grid { at: reading.block, stride: step }.row(reading.done);
    let format = returned.blocks.first().ok_or(Halt::Broken(Broken::State("GetPixelFormat に渡した場所")))?;
    let from = scaler.source_size();
    let args = vec![
        rect_block([at.x, at.y, at.size.width, at.size.height]),
        Argument::Value(from.width),
        Argument::Value(from.height),
        Argument::Block(format.clone()),
        Argument::Value(0),
        Argument::Value(len),
        Argument::Value(len),
        Argument::Value(line),
    ];
    called(&mut state.guest, (transform, state.word), TURNED_COPY, args, Next::Line(reading))
}

/// 画素を作ることを頼む。
const fn finished(reading: Reading, result: u32) -> Step<Wanted, Next> {
    Step::Ask(Wanted::Scale { reading, result }, Next::Finished)
}

/// 一行を読んで戻った後: 失敗の答えはそのまま返し、読めた行だけを残す。成功なら次の行。
pub(super) fn line_read(state: &mut State<'_>, reading: Reading, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(finished(reading, returned.value));
    }
    next(state, Reading { done: reading.done.saturating_add(1), ..reading })
}

/// 読んだ行から画素を作って書き、呼び出しの答えを返す。源の答え `result` が失敗なら、読めた行で作り終える出力の行だけを書く。
/// 読みの置き場は呼んだ側が返す。
///
/// # Errors
///
/// 読み書きできなければ access violation。
///
/// # 契約
/// - 後: 答えは `result` か、大きさの拒みの HRESULT @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::a_finished_copy_answers_the_source)
pub fn scaled_out(state: &mut State<'_>, reading: Reading, result: u32) -> Result<u32, Halt> {
    match written(state, reading, result) {
        Ok(()) => Ok(result),
        Err(stop) => settled(Err(stop)).map(|answer: Answer| answer.value),
    }
}

/// [`scaled_out`] の中身。
fn written(state: &mut State<'_>, reading: Reading, result: u32) -> Result<(), Stop> {
    let found = scaled(state, reading.this)?;
    let (scaler, mut held) = (Rc::clone(&found.scaler), std::mem::take(&mut found.held));
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &held).ok_or(Refusal::InvalidArgument)?;
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(scaler.source_size().width))?;
    let mut lines = Vec::new();
    let held_rows = Grid { at: reading.block, stride: step };
    for (at, y) in part.reads().iter().zip(0..reading.done) {
        let row = row_len(format, at.size.width)?;
        lines.push(state.guest.read_vec(Va::new(held_rows.row(y)), row)?);
    }
    let done = if failed(result) { part.completed(lines.len()) } else { rect.size.height };
    let bytes = if done == 0 {
        Vec::new()
    } else {
        let shown = Rect { size: sake_image::Size { height: done, ..rect.size }, ..rect };
        scaler.part(shown, &held).ok_or(Refusal::InvalidArgument)?.pixels(&mut held, lines)
    };
    let found = scaled(state, reading.this)?;
    if failed(result) {
        // 源が断った写しの後は、何も使い回さない。行の途中で断られたら、次の写しは止まる。
        found.broken = reading.done != 0;
    } else {
        found.held = held;
    }
    let answered = scaler.format();
    let row = row_len(answered, rect.size.width)?;
    let shown = Grid { at: reading.out, stride: reading.stride };
    for (line, y) in bytes.chunks(row.max(1)).zip(0_u32..) {
        pasted(&mut state.guest, Va::new(shown.row(y)), line, (answered, rect.size.width), false)?;
    }
    Ok(())
}
