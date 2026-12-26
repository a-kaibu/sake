//! ゲームの流れの JPEG の絵の上の、大きさの変換と向きの変換の写し。
//!
//! Windows は源の絵の変換の入口を通して、要る行を順に縮めながら解読する (guest/wicstjs.golden)。割合を変えた写しと、解読した行より
//! 上の行の写しは先頭から読み直す。ここは要る行を順に流れから読んで集め、揃ってから画素を作る。集めた行は写しの途中の状態に
//! 持つので、どこで保存しても続きから動く。

use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_num::{Absent, OrAbsent as _};
use sake_image::{Held, Rect, Scaler, Shrink, Size, Turn};
use sake_save::Save;
use sake_windowscodecs_core::grid::Grid;
use sake_windowscodecs_core::incoming::scan::Pulled;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::shrunk::{self, Heights, Turned};

use super::copy::{Copying, asked, ticketed};
use super::{Waiting, jpg};
use crate::Windowscodecs;
use crate::frame;
use crate::objects::{Facts, Halt, Object, given, object, object_mut, read_many};
use crate::scaler::State;
use crate::source::{self, Buffer};
use crate::transform::Turning;

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// 集めている源の行。
#[derive(Clone, Debug, Save)]
pub(crate) struct Pull {
    /// 写しを頼まれた変換の物。
    #[save(1)]
    consumer: u32,
    /// 写す矩形 (変換の答えの座標)。
    #[save(2)]
    rect: Rect,
    /// 源を解読する割合。
    #[save(3)]
    shrink: Shrink,
    /// 読む源の矩形の順 (縮めた絵の座標)。
    #[save(4)]
    bands: Vec<Rect>,
    /// 読めた矩形ごとの詰めた行。流れが途中で断れば、最後の矩形は揃った行だけ。
    #[save(5)]
    read: Vec<Vec<u8>>,
}

/// `this` がゲームの流れの JPEG の絵の上の大きさの変換か向きの変換なら、その源の絵。
///
/// # 契約
/// - 後: 初期化した変換の源が流れの JPEG の絵ならその番地、他は `None` @test(sake::guests wicstjs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表に無ければ `None`)
pub(super) fn over(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Option<u32> {
    let under = match ctx.dll().objects.kind_ref(this)? {
        Object::Scaler(State::Ready(scaling)) => scaling.source,
        Object::Turner(Turning::Ready(turner)) => turner.source,
        Object::Scaler(State::New | State::Refused(_)) | Object::Turner(Turning::New | Turning::Refused(_)) | Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestScaler(_) | Object::GuestBitmap(_) | Object::GuestDirect(_) | Object::GuestDirectScaler(_) => return None,
    };
    (source::streamed(ctx, under) == Some(sake_image::Container::Jpeg)).then_some(under)
}

/// 変換の CopyPixels を始める。`(this, source)` は変換の物と源の絵。
///
/// # 契約
/// - 拒む: 引数の違いは [`source::asked`] の答え
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (拒む)
pub(super) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under): (u32, u32), rect: Va, buffer: Buffer, out: Va) -> Result<Reply, Halt> {
    let size = source::facts(ctx, API, this)?.size;
    given(out)?;
    let words = source::words_at(ctx, rect, size)?;
    let Some(rect) = source::asked(ctx, API, this, words, buffer)? else { return Ok(Reply::Return(S_OK)) };
    let whole = source::facts(ctx, API, under)?.size;
    let (shrink, bands) = match object(ctx, API, this)? {
        Object::Scaler(state) => {
            let scaling = state.ready()?;
            if scaling.direct {
                (scaling.shrink, vec![rect])
            } else {
                (scaling.shrink, scaling.scaler.part(rect, &scaling.held).ok_or(Refusal::InvalidArgument)?.reads())
            }
        }
        Object::Turner(turner) => (Shrink::Whole, vec![turner.ready()?.turn.source(whole, rect).ok_or(Refusal::InvalidArgument)?]),
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestScaler(_) | Object::GuestBitmap(_) | Object::GuestDirect(_) | Object::GuestDirectScaler(_) => return Err(state("流れの絵の上の変換").into()),
    };
    let Some(Object::Decoder(decoding)) = ctx.dll().objects.kind_ref(under) else { return Err(state("変換の源の絵").into()) };
    let crate::flow::Tap::Guest(stream) = decoding.tap else { return Err(state("変換の源の流れ").into()) };
    jpg::stream_of(ctx, under)?.scaled(shrink);
    let pull = Pull { consumer: this, rect, shrink, bands, read: Vec::new() };
    let copying = Copying { this: under, stream, x: 0, y: 0, width: 0, height: 0, stride: buffer.stride, out, waiting: Waiting::Plain, lines: None, pull: Some(pull) };
    let ticket = ticketed(ctx)?;
    next(ctx, ticket, copying)
}

/// 次の矩形を読み始める。残りが無ければ画素を作る。
///
/// # 契約
/// - 拒む: [`pursued`] の拒むもの
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 写しはどれでも
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut copying: Copying) -> Result<Reply, Halt> {
    let pull = copying.pull.as_ref().ok_or(state("集めている源の行"))?;
    let Some(&band) = pull.bands.get(pull.read.len()) else { return finished(ctx, copying, S_OK) };
    let shrink = pull.shrink;
    let whole = source::facts(ctx, API, copying.this)?.size;
    // 縮めた行が使う、元の絵の行まで読む。
    let rows = shrunk::band(band, Heights { whole: whole.height, small: shrink.size(whole).height });
    (copying.y, copying.height) = (rows.top, rows.height());
    let pulled = jpg::stream_of(ctx, copying.this)?.begin(rows);
    pursued(ctx, ticket, copying, pulled)
}

/// 読みが `pulled` になった後: 次の呼び出しか、揃った行を集めて先へ進む。
///
/// # 契約
/// - 拒む: 読む順を測っていない答えは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、画素を書いた答え @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 状態はどれでも
pub(super) fn pursued(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut copying: Copying, pulled: Pulled) -> Result<Reply, Halt> {
    let (result, ready) = match pulled {
        Pulled::Ask(ask) => return asked(ctx, ticket, copying, ask),
        Pulled::Ready => (S_OK, u32::MAX),
        Pulled::Failed { result, ready } => (result, ready),
        Pulled::Unmeasured => return Err(sake::win::api::unsupported(API, crate::cases::WindowscodecsCase::UnmeasuredFile).into()),
    };
    let whole = source::facts(ctx, API, copying.this)?.size;
    let pull = copying.pull.as_mut().ok_or(state("集めている源の行"))?;
    let band = *pull.bands.get(pull.read.len()).ok_or(state("読んでいる矩形"))?;
    let rows = shrunk::reached(band, ready, Heights { whole: whole.height, small: pull.shrink.size(whole).height });
    let line = if rows.is_empty() {
        Vec::new()
    } else {
        let picture = jpg::decoded(jpg::stream_of(ctx, copying.this)?, pull.shrink)?;
        frame::drawn(&picture, band, &rows)?.bytes
    };
    // 行の足りない失敗は、そこで写しを終える。
    if result != S_OK {
        if !line.is_empty() {
            pull.read.push(line);
        }
        return finished(ctx, copying, result);
    }
    pull.read.push(line);
    next(ctx, ticket, copying)
}

/// 集めた行から画素を作って書き、`result` を答える。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 読めた行で作れる画素だけを書く。失敗した写しの後は、大きさの変換は何も使い回さない @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, result: u32) -> Result<Reply, Halt> {
    let pull = copying.pull.ok_or(state("集めている源の行"))?;
    let to = (copying.out, copying.stride);
    match object(ctx, API, pull.consumer)? {
        Object::Scaler(scaler) => {
            let scaling = scaler.ready()?;
            let scaler = Rc::clone(&scaling.scaler);
            if scaling.direct {
                let line = pull.read.concat();
                let format = source::facts(ctx, API, copying.this)?.format;
                let turned = Turned { turn: Turn::of_options(0), format, part: pull.rect, rect: pull.rect, scaler: Some(&scaler) };
                placed(ctx, &turned, &line, to)?;
            } else {
                scaled(ctx, (&pull, &scaler), result, to)?;
            }
        }
        Object::Turner(turner) => {
            let turn = turner.ready()?.turn;
            let Facts { size, format, .. } = source::facts(ctx, API, copying.this)?;
            let part = turn.source(size, pull.rect).ok_or(Refusal::InvalidArgument)?;
            let turned = Turned { turn, format, part, rect: pull.rect, scaler: None };
            placed(ctx, &turned, &pull.read.concat(), to)?;
        }
        Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestScaler(_) | Object::GuestBitmap(_) | Object::GuestDirect(_) | Object::GuestDirectScaler(_) => return Err(state("流れの絵の上の変換").into()),
    }
    Ok(Reply::Return(result))
}

/// 大きさを計算する変換の画素を書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 読めた行で作り終える出力の行を書く @test(sake::guests wicstjs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも
fn scaled(ctx: &mut Ctx<'_, '_, Windowscodecs>, (pull, scaler): (&Pull, &Scaler), result: u32, (out, stride): (Va, u32)) -> Result<(), Halt> {
    let Object::Scaler(State::Ready(scaling)) = object_mut(ctx, API, pull.consumer)? else { return Err(state("大きさの変換").into()) };
    let mut held = std::mem::take(&mut scaling.held);
    let part = scaler.part(pull.rect, &held).ok_or(Refusal::InvalidArgument)?;
    let done = if result == S_OK { pull.rect.size.height } else { part.completed(pull.read.len()) };
    let bytes = if done == 0 {
        Vec::new()
    } else {
        let shown = Rect { size: Size { height: done, ..pull.rect.size }, ..pull.rect };
        scaler.part(shown, &held).ok_or(Refusal::InvalidArgument)?.pixels(&mut held, pull.read.clone())
    };
    let Object::Scaler(State::Ready(scaling)) = object_mut(ctx, API, pull.consumer)? else { return Err(state("大きさの変換").into()) };
    scaling.held = if result == S_OK { held } else { Held::default() };
    let rows = source::Rows { bytes, whole: false };
    source::laid(ctx, &rows, (scaler.format(), pull.rect.size.width), (out, stride))
}

/// 向きを変えるだけの写しの行を、置き場 `(out, stride)` へ書く。失敗した写しは、読めた画素の所だけを書く。
///
/// # 契約
/// - 拒む: 読み書きできなければ access violation の答え
/// - 後: 読めた行の画素のある所だけを書く @test(sake::guests wicstjse::the_default_host_matches_windows) @test(sake::guests wicstjsh::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 行の数はどれでも
fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, turned: &Turned<'_>, line: &[u8], (out, stride): (Va, u32)) -> Result<(), Halt> {
    let format = turned.scaler.map(Scaler::format).absent(Absent::Unset, turned.format);
    let width = turned.rect.size.width;
    let placed = Grid { at: out.get(), stride };
    for (line, y) in turned.lines(line).iter().zip(0_u32..) {
        if line.empty() {
            continue;
        }
        let at = Va::new(placed.row(y));
        if line.full() {
            source::pasted(ctx, at, &line.bytes, (format, width), false)?;
            continue;
        }
        let merged = line.over(&read_many(ctx, at, line.bytes.len())?);
        source::pasted(ctx, at, &merged, (format, width), false)?;
    }
    Ok(())
}
