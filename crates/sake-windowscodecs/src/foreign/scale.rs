//! ゲストの作った源の上の大きさの変換 (IWICBitmapScaler)。
//!
//! 全て Windows 実機 (guest/wicguestscale.golden) で測った。F は GetPixelFormat、T は QueryInterface(IWICBitmapSourceTransform)、
//! U は QueryInterface([`IID_CONVERTING`])、S は GetSize、P は CopyPalette、Q は QueryInterface(IWICPlanarBitmapSourceTransform)。
//! - 初期化は T F U の後で、0 の大きさと二度目の初期化を断る。次の F の後で大きすぎる大きさを、その次の F の後で知らない補間を断る。
//! - 8 ビットの青緑赤と灰色の形式はここで S Q。他の形式は S F S (索引なら P) Q。大きさは一度目の S で、形式は S の前の最後の F。
//! - CopyPixels は源を一行ずつ読む。行の幅と大きさは、8 ビットの青緑赤と灰色の形式は読む左端から源の右端まで、他は源の一行を 4 の
//!   倍数にしたもの。途中で断られたら、作り終えた出力の行だけを書く。初めの行で断られた後は何も使い回さない。
//! - 二行目より後で断られた後に Windows が残す行は補間ごとに違い、測れていないので、次の CopyPixels は止まる。
//! - GetResolution は出力先をそのまま源に渡す。CopyPalette は PALETTEUNAVAILABLE。

use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Format, Held, Interpolation, Palette, Rect, ScaleRefused, Scaler, Size};
use sake_save::Save;

use super::create::dropped;
use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, IID_CONVERTING, IID_PLANAR, IID_TRANSFORM};
use super::{alone, asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::loads::inked;
use crate::needs;
use crate::objects::{Halt, Object, made, object, object_mut, palette_at, read_many};
use crate::scaler::{State, interpolation, scaler_case};
use crate::source::{Buffer, pasted, row_len, words_at};
use sake_windowscodecs_core::buffer::{aligned, scaled};
use sake_windowscodecs_core::rect::clipped;
use sake_windowscodecs_core::refusal::Refusal;

/// 初期化で呼んでいる方法の名前。
const API: &str = "IWICBitmapScaler::Initialize";
/// 写しで呼んでいる方法の名前。
const COPY: &str = "IWICBitmapSource::CopyPixels";

/// ゲストの作った源の上の、初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaled {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(super) source: u32,
    /// 計算。
    #[save(2)]
    scaler: Rc<Scaler>,
    /// 前の CopyPixels から残る源の行。
    #[save(3)]
    held: Held,
    /// 源が行の途中で断ったか。そのあと Windows の残す行は測れていないので、次の写しは止まる。
    #[save(4)]
    broken: bool,
}

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 作る物。
    #[save(1)]
    this: u32,
    /// 源。
    #[save(2)]
    source: u32,
    /// 頼まれた大きさ。
    #[save(3)]
    target: Size,
    /// 頼まれた補間の語。
    #[save(4)]
    mode: u32,
}

/// 形式を聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Known {
    /// 引数。
    #[save(1)]
    start: Start,
    /// 源の形式。
    #[save(2)]
    format: Format,
}

/// 大きさを聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Measured {
    /// 形式まで。
    #[save(1)]
    known: Known,
    /// 源の大きさ。
    #[save(2)]
    size: Size,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    #[save(3)]
    palette: u32,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 大きさの変換。
    #[save(1)]
    this: u32,
    /// 写す矩形の語。
    #[save(2)]
    words: [i32; 4],
    /// 呼んだ側の置き場。
    #[save(3)]
    out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    stride: u32,
    /// 源の行を読むブロック。
    #[save(5)]
    block: u32,
    /// 読んだ行の数。
    #[save(6)]
    done: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// [`IID_TRANSFORM`] を尋ねた。
    #[save(1)]
    Transform(#[save(1)] Start),
    /// 一度目の形式を聞いた。
    #[save(2)]
    First(#[save(1)] Start),
    /// [`IID_CONVERTING`] を尋ねた。
    #[save(3)]
    Converting(#[save(1)] Start),
    /// 二度目の形式を聞いた。
    #[save(4)]
    Second(#[save(1)] Start),
    /// 三度目の形式を聞いた。
    #[save(5)]
    Third(#[save(1)] Start),
    /// 一度目の大きさを聞いた。
    #[save(6)]
    Size(#[save(1)] Known),
    /// 形式をもう一度聞いた。
    #[save(7)]
    Again(#[save(1)] Measured),
    /// 大きさをもう一度聞いた。
    #[save(8)]
    Resized(#[save(1)] Measured),
    /// パレットを聞いた。
    #[save(9)]
    Palette(#[save(1)] Measured),
    /// [`IID_PLANAR`] を尋ねた。
    #[save(10)]
    Planar(#[save(1)] Measured),
    /// 源の行を読んだ。
    #[save(11)]
    Read(#[save(1)] Reading),
}

/// 源の一行を聞く幅が、読む左端から源の右端までの形式か。
///
/// # 契約
/// - 後: 8 ビットの青緑赤の形式と灰色 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
const fn native(format: Format) -> bool {
    matches!(format, Format::Gray8 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32)
}

/// 初期化を始める。
///
/// # 契約
/// - 前: `this` は大きさの変換、`source` はゲストの作った源 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, target: Size, mode: u32) -> Result<Reply, Halt> {
    if !matches!(object(ctx, API, this)?, Object::Scaler(_) | Object::GuestScaler(_)) {
        return Err(unsupported(API, WindowscodecsCase::NotWicObject).into());
    }
    let start = Start { this, source, target, mode };
    queried(ctx, source, IID_TRANSFORM, super::Step::Scale(Step::Transform(start)))
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Scale(step))
}

/// Q を尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn planar(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    queried(ctx, measured.known.start.source, IID_PLANAR, super::Step::Scale(Step::Planar(measured)))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。ほかは初期化と写しの拒み
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Transform(start) => {
            alone(API, result)?;
            formatted(ctx, start.source, Step::First(start))
        }
        Step::First(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            queried(ctx, start.source, IID_CONVERTING, super::Step::Scale(Step::Converting(start)))
        }
        Step::Converting(start) => {
            alone(API, result)?;
            if start.target.width == 0 || start.target.height == 0 {
                return Err(Refusal::InvalidArgument.into());
            }
            if matches!(object(ctx, API, start.this)?, Object::GuestScaler(_) | Object::Scaler(State::Ready(_))) {
                return Err(Refusal::WrongState.into());
            }
            formatted(ctx, start.source, Step::Second(start))
        }
        Step::Second(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            scaled(format_in(API, contents)?.bits(), start.target)?;
            formatted(ctx, start.source, Step::Third(start))
        }
        Step::Third(start) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let format = format_in(API, contents)?;
            if let Err(refused) = interpolation(start.mode) {
                let answered = answering(start.mode, format)?;
                *object_mut(ctx, API, start.this)? = Object::Scaler(State::Refused(answered));
                return Err(refused.into());
            }
            sized(ctx, start.source, super::Step::Scale(Step::Size(Known { start, format })))
        }
        Step::Size(known) => {
            if failed(result) {
                // 初めの大きさで断られた物は、索引の形式でなければ、知らない補間を断ったときと同じく形式だけは答える。
                if !matches!(known.format, Format::Index(_)) {
                    let answered = answering(known.start.mode, known.format)?;
                    *object_mut(ctx, API, known.start.this)? = Object::Scaler(State::Refused(answered));
                }
                return Ok(Reply::Return(result));
            }
            let measured = Measured { known, size: size_in(contents)?, palette: 0 };
            if native(known.format) {
                return planar(ctx, measured);
            }
            formatted(ctx, known.start.source, Step::Again(measured))
        }
        Step::Again(measured) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            sized(ctx, measured.known.start.source, super::Step::Scale(Step::Resized(measured)))
        }
        Step::Resized(measured) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            if !matches!(measured.known.format, Format::Index(_)) {
                return planar(ctx, measured);
            }
            let palette = made(ctx, Object::Palette(Palette::default()))?;
            let step = Step::Palette(Measured { palette, ..measured });
            asked(ctx, measured.known.start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Scale(step))
        }
        Step::Palette(measured) => {
            if failed(result) {
                dropped(ctx, measured.palette)?;
                return Ok(Reply::Return(result));
            }
            planar(ctx, measured)
        }
        Step::Planar(measured) => {
            alone(API, result)?;
            ready(ctx, measured)
        }
        Step::Read(reading) => read_back(ctx, reading, result),
    }
}

/// 補間の語 `mode` で形式 `format` を変換するときの答える形式。知らない補間は最近傍と数える。
///
/// # 契約
/// - 拒む: 扱わない変換は `FloatScaler` で止まる
/// - 後: 答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
fn answering(mode: u32, format: Format) -> Result<Format, Halt> {
    let mode = interpolation(mode).unwrap_or(Interpolation::Nearest);
    Scaler::answering(mode, format).map_err(|refused| scaler_case(API, refused))
}

/// 聞き終えたもので大きさの変換を作り、源の参照を持つ。
///
/// # 契約
/// - 拒む: パレットの色が無ければ `PaletteUnavailable`、扱わない変換は `FloatScaler`・`HugeScaler` で止まる
/// - 後: 大きさの変換は初期化し、源に AddRef して S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn ready(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    let Measured { known: Known { start, format }, size, palette } = measured;
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    if colors.as_ref().is_some_and(|colors| colors.colors().is_empty()) {
        return Err(Refusal::PaletteUnavailable.into());
    }
    let mode = interpolation(start.mode)?;
    let scaler = Scaler::new(mode, format, colors.as_ref(), size, start.target).map_err(|refused: ScaleRefused| scaler_case(API, refused))?;
    if format == Format::Cmyk32 {
        inked(ctx)?;
    }
    *object_mut(ctx, API, start.this)? = Object::GuestScaler(Scaled { source: start.source, scaler: Rc::new(scaler), held: Held::default(), broken: false });
    Ok(series::methods(ctx, vec![Method::add_ref(start.source)], S_OK)?)
}

/// 大きさと形式。
///
/// # 契約
/// - 後: 頼まれた大きさと、答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 物はどれでも (写すだけ)
pub(super) fn shown(scaled: &Scaled) -> (Size, Format) {
    (scaled.scaler.size(), scaled.scaler.format())
}

/// CopyPixels を始める: 引数を確かめ、読む行があれば一行目を読む。
///
/// # 契約
/// - 拒む: 出力先の NULL と絵からはみ出す矩形は E_INVALIDARG、行の幅と大きさの足りない置き場は [`Buffer::holds`] の答え、矩形を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか、読まずに作った画素 @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読みの置き場を取る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: u32) -> Result<Reply, Halt> {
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

/// 次に読む行を読むか、読み終えていれば画素を作る。
///
/// # 契約
/// - 拒む: 読みの置き場が大きすぎれば桁あふれ、取れなければ `OutOfMemory`
/// - 後: 源の CopyPixels の呼び出しか、S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, source) = (Rc::clone(&scaled.scaler), scaled.source);
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &scaled.held).ok_or(Refusal::InvalidArgument)?;
    let reads = part.reads();
    let Some(at) = usize::try_from(reading.done).ok().and_then(|done| reads.get(done)).copied() else {
        return finished(ctx, reading, S_OK);
    };
    let from = scaler.source_size();
    let format = scaler.source_format();
    let (len, step) = if native(format) {
        let len = u32::try_from(row_len(format, from.width.saturating_sub(at.x))?).map_err(|_| Refusal::ValueOverflow)?;
        (len, aligned(format.row_bytes(from.width))?)
    } else {
        let step = aligned(format.row_bytes(from.width))?;
        (step, step)
    };
    let block = if reading.block == 0 {
        let bytes = u64::from(step).wrapping_mul(u64::try_from(reads.len()).map_err(|_| Refusal::ValueOverflow)?);
        needs::block(ctx, u32::try_from(bytes).map_err(|_| Refusal::ValueOverflow)?)?.ok_or(Refusal::OutOfMemory)?
    } else {
        reading.block
    };
    let line = block.wrapping_add(step.wrapping_mul(reading.done));
    let args = vec![Arg::Block(rect_bytes([at.x, at.y, at.size.width, at.size.height])), Arg::Value(len), Arg::Value(len), Arg::Value(line)];
    asked(ctx, source, COPY_PIXELS, args, super::Step::Scale(Step::Read(Reading { block, ..reading })))
}

/// 一行を読んで戻った続き。
///
/// # 契約
/// - 後: 失敗の答えはそのまま返し、読めた行だけを残す。成功なら次の行 @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object_mut(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, mut held) = (Rc::clone(&scaled.scaler), std::mem::take(&mut scaled.held));
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &held).ok_or(Refusal::InvalidArgument)?;
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(scaler.source_size().width))?;
    let mut lines = Vec::new();
    for (at, y) in part.reads().iter().zip(0..reading.done) {
        let row = row_len(format, at.size.width)?;
        lines.push(read_many(ctx, Va::new(reading.block.wrapping_add(step.wrapping_mul(y))), row)?);
    }
    if reading.block != 0 && !needs::free_block(ctx, reading.block) {
        return Err(state("大きさの変換の置き場").into());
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
    let mut at = reading.out;
    for line in bytes.chunks(row.max(1)) {
        pasted(ctx, Va::new(at), line, (answered, rect.size.width), false)?;
        at = at.wrapping_add(reading.stride);
    }
    Ok(Reply::Return(result))
}
