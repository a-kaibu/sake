//! ゲストの作った源の上の形式の変換器の CopyPixels。
//! 同じ形式なら源の CopyPixels そのもので、他は矩形の位置を確かめずに、源を行ごとに読んで変える。
//!
//! 全て Windows 実機 (guest/wicguestconv.golden・guest/wicstackb.golden) で測った。

use std::rc::Rc;

use sake_core::end::Broken;
use sake_image::{Container, Errors, Format, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::guest::{Stepped, asked_words, freed};
use super::{Call, Next, State, Wanted, pasted, row_len};
use crate::answering::{Stop, given};
use crate::buffer::{Lines, aligned, wide_enough};
use crate::converting::{Converter, Ready};
use crate::grid::Grid;
use crate::guestly::{called, failed, rect_block};
use crate::object::Object;
use crate::pulled::{Pull, Wanted as Rows};
use crate::rect::extent;
use crate::refusal::Refusal;
use crate::source::{locks, streamed};
use crate::turned;

/// IWICBitmapSource の CopyPixels の表の番号。
const COPY_PIXELS: u32 = 7;

/// 写しの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Run {
    /// 変換器。
    this: u32,
    /// 呼んだ側の矩形の位置。
    at: (u32, u32),
    /// 呼んだ側の矩形の幅。
    width: u32,
    /// 呼んだ側の置き場。
    out: u32,
    /// 呼んだ側の行の幅。
    stride: u32,
    /// 源の 1 行の置き場のブロック。
    block: u32,
    /// 源の行の幅。
    row: u32,
    /// 次に読む行。
    down: u32,
    /// 残りの行の数。
    left: u32,
    /// 源が WIC のビットマップかゲームの流れの PNG の絵か。前の行と頼んだ行をそれぞれ一度の CopyPixels で読む。
    at_once: bool,
}

impl Run {
    /// 読みの進み。
    const fn pull(self) -> Pull {
        Pull { x: self.at.0, y: self.at.1, down: self.down, left: self.left, at_once: self.at_once }
    }
}

/// ゲストの作った源の上の変換器 `this` の中身。
fn ready<'a>(state: &'a mut State<'_>, this: u32) -> Result<&'a mut Ready, Halt> {
    match state.objects.kind_mut(this) {
        Some(Object::Converter(Converter::Ready(ready))) => Ok(ready),
        _ => Err(Halt::Broken(Broken::State("画素の形式の変換器"))),
    }
}

/// 大きさ `size` を初期化で覚えた変換器の写しを始める。
pub(super) fn started(state: &mut State<'_>, call: Call, size: Size) -> Stepped {
    let Call { this, rect, stride, size: bytes, out } = call;
    let found = ready(state, this)?;
    let (source, from, to) = (found.source, found.conversion.from(), found.conversion.to());
    if from == to {
        given(out.get())?;
        let rect = if rect.get() == 0 { rect_block([0, 0, size.width, size.height]) } else { Argument::Value(rect.get()) };
        let args = vec![rect, Argument::Value(stride), Argument::Value(bytes), Argument::Value(out.get())];
        return called(&mut state.guest, (source, state.word), COPY_PIXELS, args, Next::Passed);
    }
    given(out.get())?;
    let words = asked_words(state, rect, size)?;
    let extent = extent(words)?;
    let written = turned::bounded(to, extent, stride)?;
    wide_enough(written, stride)?;
    Lines { row: written, stride, height: extent.height }.long_enough(bytes)?;
    if extent.height == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let [x, y, _, _] = words.map(i32::cast_unsigned);
    // ゲームの流れの PNG の絵は、ビットマップと同じに、要る行を一度に頼む (途中の失敗は、絵が揃った行だけを書いて S_OK を
    // 返す)。BMP の絵は 1 行ずつ頼む (途中の失敗はその行で止まり、前の行だけが変わって残る)。
    let at_once = locks(state.objects, source) || streamed(state.objects, source) == Some(Container::Png);
    let found = ready(state, this)?;
    let lead = if found.conversion.carries() { found.conversion.lead(&found.errors, y).absent(Absent::NotFound, y) } else { y };
    let wanted = Rows { y, height: extent.height, lead };
    let (row, room) = if at_once {
        let row = aligned(from.row_bytes(extent.width))?;
        (row, wanted.room(row).ok_or(Refusal::ValueOverflow)?)
    } else {
        let row = aligned(from.row_bytes(size.width))?;
        (row, row.max(aligned(from.row_bytes(extent.width))?))
    };
    let run = Run { this, at: (x, y), width: extent.width, out: out.get(), stride, block: 0, row, down: lead, left: wanted.count(), at_once };
    Ok(Step::Ask(Wanted::Alloc(room), Next::Converting(run)))
}

/// 読みの置き場を取った後。
pub(super) fn allocated(state: &mut State<'_>, run: Run, block: Option<u32>) -> Stepped {
    let block = block.ok_or(Refusal::OutOfMemory)?;
    next(state, Run { block, ..run })
}

/// 次の行の読み。読み終えていれば置き場を返して S_OK。
fn next(state: &mut State<'_>, run: Run) -> Stepped {
    if run.left == 0 {
        return Ok(freed(run.block, 0));
    }
    let source = ready(state, run.this)?.source;
    let pull = run.pull();
    let rows = pull.count();
    let block = Grid { at: run.block, stride: run.row };
    let args = vec![
        rect_block([pull.start(), run.down, run.width, rows]),
        Argument::Value(run.row),
        Argument::Value(block.wrapped_area(rows)),
        Argument::Value(run.block),
    ];
    called(&mut state.guest, (source, state.word), COPY_PIXELS, args, Next::Converted(run))
}

/// 源の行を読んで戻った後: 変えて呼んだ側の置き場へ写し、次を読む。源の失敗はそのまま返し、それまでの行は残る。
pub(super) fn read_back(state: &mut State<'_>, run: Run, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(freed(run.block, returned.value));
    }
    let pull = run.pull();
    let block = Grid { at: run.block, stride: run.row };
    for index in 0..pull.count() {
        converted_row(state, Run { block: block.row(index), down: pull.line(index).down, ..run })?;
    }
    let after = pull.advanced();
    next(state, Run { down: after.down, left: after.left, ..run })
}

/// 置き場の行 `run.block` を、絵の行 `run.down` として変えて写す。前の行は誤差を進めるだけで、書かない。
fn converted_row(state: &mut State<'_>, run: Run) -> Result<(), Stop> {
    let found = ready(state, run.this)?;
    let conversion = Rc::clone(&found.conversion);
    let mut errors = if conversion.carries() { found.errors.clone() } else { Errors::default() };
    let (from, to): (Format, Format) = (conversion.from(), conversion.to());
    let line = state.guest.read_vec(Va::new(run.block), row_len(from, run.width)?)?;
    let mut target = vec![0; row_len(to, run.width)?];
    let pull = run.pull();
    let early = pull.before();
    let shown: &mut [u8] = if early { &mut [] } else { &mut target };
    conversion.row(&mut errors, sake_image::Run { x: pull.start(), y: run.down, width: run.width }, &line, shown);
    if conversion.carries() {
        ready(state, run.this)?.errors = errors;
    }
    if !early {
        let at = pull.written(Grid { at: run.out, stride: run.stride });
        pasted(&mut state.guest, Va::new(at), &target, (to, run.width), false)?;
    }
    Ok(())
}
