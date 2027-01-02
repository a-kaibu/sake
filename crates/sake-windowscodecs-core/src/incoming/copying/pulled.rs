//! JPEG の絵の上の、大きさの変換と向きの変換の写し。
//!
//! Windows は源の絵の変換の入口を通して、要る行を順に縮めながら解読する (guest/wicstjs.golden)。割合を変えた写しと、解読した行より
//! 上の行の写しは先頭から読み直す。ここは要る行を順に流れから読んで集め、揃ってから画素を作る。集めた行は写しの途中の状態に
//! 持つので、どこで保存しても続きから動く。

use std::rc::Rc;

use sake_image::{Container, Held, Rect, Scaler, Shrink, Size, Turn};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::guest::Va;

use super::{Copying, State, Stepped, argued, asked, broken, ended, jpg, unsupported, write};
use crate::answering::Stop;
use crate::cases::WindowscodecsCase;
use crate::decoder::state::Tap;
use crate::grid::Grid;
use crate::incoming::scan::Pulled;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::scaling::State as Scaling;
use crate::shrunk::{self, Heights, Turned};
use crate::source::pixels::{Call, laid, pasted};
use crate::source::rows::Rows;
use crate::source::{Facts, Objects, facts, streamed};
use crate::turning::Turning;

/// 集めている源の行。
#[derive(Clone, Debug, Save)]
pub struct Pull {
    /// 写しを頼まれた変換の物。
    consumer: u32,
    /// 写す矩形 (変換の答えの座標)。
    rect: Rect,
    /// 源を解読する割合。
    shrink: Shrink,
    /// 読む源の矩形の順 (縮めた絵の座標)。
    bands: Vec<Rect>,
    /// 読めた矩形ごとの詰めた行。流れが途中で断れば、最後の矩形は揃った行だけ。
    read: Vec<Vec<u8>>,
}

/// `this` がゲームの流れの JPEG の絵の上の大きさの変換か向きの変換なら、その源の絵。
pub(super) fn over(objects: &Objects, this: u32) -> Option<u32> {
    let under = match objects.kind_ref(this)? {
        Object::Scaler(Scaling::Ready(scaling)) => scaling.source,
        Object::Turner(Turning::Ready(turner)) => turner.source,
        Object::Scaler(Scaling::New | Scaling::Refused(_)) | Object::Turner(Turning::New | Turning::Refused(_)) | Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestScaler(_) | Object::GuestBitmap(_) | Object::GuestDirect(_) | Object::GuestDirectScaler(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => return None,
    };
    (streamed(objects, under) == Some(Container::Jpeg)).then_some(under)
}

/// 変換の CopyPixels を始める。`under` は源の絵。
pub(super) fn started(state: &mut State<'_>, under: u32, call: Call) -> Stepped {
    let this = call.this;
    let Some(rect) = argued(state, call)? else { return Ok(ended(0)) };
    let whole = facts(state.objects, under)?.size;
    let (shrink, bands) = match state.objects.kind_ref(this) {
        Some(Object::Scaler(scaler)) => {
            let scaling = scaler.ready()?;
            if scaling.direct {
                (scaling.shrink, vec![rect])
            } else {
                (scaling.shrink, scaling.scaler.part(rect, &scaling.held).ok_or(Refusal::InvalidArgument)?.reads())
            }
        }
        Some(Object::Turner(turner)) => (Shrink::Whole, vec![turner.ready()?.turn.source(whole, rect).ok_or(Refusal::InvalidArgument)?]),
        _ => return Err(broken("流れの絵の上の変換")),
    };
    let Some(Object::Decoder(decoding)) = state.objects.kind_ref(under) else { return Err(broken("変換の源の絵")) };
    let Tap::Guest(stream) = decoding.tap else { return Err(broken("変換の源の流れ")) };
    let source = jpg::stream_of(state, under)?;
    source.relay();
    source.scaled(shrink);
    let pull = Pull { consumer: this, rect, shrink, bands, read: Vec::new() };
    next(state, Copying { stride: call.stride, pull: Some(pull), ..Copying::at(under, stream, call.out) })
}

/// 次の矩形を読み始める。残りが無ければ画素を作る。
fn next(state: &mut State<'_>, mut copying: Copying) -> Stepped {
    let pull = copying.pull.as_ref().ok_or_else(|| broken("集めている源の行"))?;
    let Some(&band) = pull.bands.get(pull.read.len()) else { return finished(state, copying, 0) };
    let shrink = pull.shrink;
    let whole = facts(state.objects, copying.this)?.size;
    // 縮めた行が使う、元の絵の行まで読む。
    let rows = shrunk::band(band, Heights { whole: whole.height, small: shrink.size(whole).height });
    (copying.rect.y, copying.rect.size.height) = (rows.top, rows.height());
    let pulled = jpg::stream_of(state, copying.this)?.begin(rows);
    pursued(state, copying, pulled)
}

/// 読みが `pulled` になった後: 次の呼び出しか、揃った行を集めて先へ進む。
pub(super) fn pursued(state: &mut State<'_>, mut copying: Copying, pulled: Pulled) -> Stepped {
    let (result, ready) = match pulled {
        Pulled::Ask(ask) => return asked(&mut state.guest, state.word, copying, ask),
        Pulled::Ready => (0, u32::MAX),
        Pulled::Failed { result, ready } => (result, ready),
        Pulled::Unmeasured => return Err(unsupported(WindowscodecsCase::UnmeasuredFile)),
    };
    let whole = facts(state.objects, copying.this)?.size;
    let pull = copying.pull.as_mut().ok_or_else(|| broken("集めている源の行"))?;
    let band = *pull.bands.get(pull.read.len()).ok_or_else(|| broken("読んでいる矩形"))?;
    let rows = shrunk::reached(band, ready, Heights { whole: whole.height, small: pull.shrink.size(whole).height });
    let line = if rows.is_empty() {
        Vec::new()
    } else {
        let picture = jpg::decoded(jpg::stream_of(state, copying.this)?, pull.shrink)?;
        write::drawn(&picture, band, &rows)?.bytes
    };
    // 行の足りない失敗は、そこで写しを終える。
    if result != 0 {
        if !line.is_empty() {
            pull.read.push(line);
        }
        return finished(state, copying, result);
    }
    pull.read.push(line);
    next(state, copying)
}

/// 集めた行から画素を作って書き、`result` を答える。
fn finished(state: &mut State<'_>, copying: Copying, result: u32) -> Stepped {
    let pull = copying.pull.ok_or_else(|| broken("集めている源の行"))?;
    let to = (copying.out, copying.stride);
    match state.objects.kind_ref(pull.consumer) {
        Some(Object::Scaler(scaler)) => {
            let scaling = scaler.ready()?;
            let scaler = Rc::clone(&scaling.scaler);
            if scaling.direct {
                let line = pull.read.concat();
                let format = facts(state.objects, copying.this)?.format;
                let turned = Turned { turn: Turn::of_options(0), format, part: pull.rect, rect: pull.rect, scaler: Some(&scaler) };
                placed(state, &turned, &line, to)?;
            } else {
                scaled(state, (&pull, &scaler), result, to)?;
            }
        }
        Some(Object::Turner(turner)) => {
            let turn = turner.ready()?.turn;
            let Facts { size, format, .. } = facts(state.objects, copying.this)?;
            let part = turn.source(size, pull.rect).ok_or(Refusal::InvalidArgument)?;
            let turned = Turned { turn, format, part, rect: pull.rect, scaler: None };
            placed(state, &turned, &pull.read.concat(), to)?;
        }
        _ => return Err(broken("流れの絵の上の変換")),
    }
    Ok(ended(result))
}

/// 大きさを計算する変換の画素を書く。
fn scaled(state: &mut State<'_>, (pull, scaler): (&Pull, &Scaler), result: u32, (out, stride): (Va, u32)) -> Result<(), Stop> {
    let Some(Object::Scaler(Scaling::Ready(scaling))) = state.objects.kind_mut(pull.consumer) else { return Err(broken("大きさの変換")) };
    let mut held = std::mem::take(&mut scaling.held);
    let part = scaler.part(pull.rect, &held).ok_or(Refusal::InvalidArgument)?;
    let done = if result == 0 { pull.rect.size.height } else { part.completed(pull.read.len()) };
    let bytes = if done == 0 {
        Vec::new()
    } else {
        let shown = Rect { size: Size { height: done, ..pull.rect.size }, ..pull.rect };
        scaler.part(shown, &held).ok_or(Refusal::InvalidArgument)?.pixels(&mut held, pull.read.clone())
    };
    let Some(Object::Scaler(Scaling::Ready(scaling))) = state.objects.kind_mut(pull.consumer) else { return Err(broken("大きさの変換")) };
    scaling.held = if result == 0 { held } else { Held::default() };
    let rows = Rows { bytes, whole: false };
    Ok(laid(&mut state.guest, &rows, (scaler.format(), pull.rect.size.width), Grid { at: out.get(), stride })?)
}

/// 向きを変えるだけの写しの行を、置き場 `(out, stride)` へ書く。失敗した写しは、読めた画素の所だけを書く。
fn placed(state: &mut State<'_>, turned: &Turned<'_>, line: &[u8], (out, stride): (Va, u32)) -> Result<(), Stop> {
    let format = turned.scaler.map(Scaler::format).absent(Absent::Unset, turned.format);
    let width = turned.rect.size.width;
    let placed = Grid { at: out.get(), stride };
    for (line, y) in turned.lines(line).iter().zip(0_u32..) {
        if line.empty() {
            continue;
        }
        let at = Va::new(placed.row(y));
        if line.full() {
            pasted(&mut state.guest, at, &line.bytes, (format, width), false)?;
            continue;
        }
        let merged = line.over(&state.guest.read_vec(at, line.bytes.len())?);
        pasted(&mut state.guest, at, &merged, (format, width), false)?;
    }
    Ok(())
}
