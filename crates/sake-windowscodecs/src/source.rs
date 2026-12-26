//! 絵の源 (IWICBitmapSource): 大きさ・形式・解像度・パレットと、源をたどって読む画素。
//!
//! 全て Windows 実機 (guest/wicedge.golden・guest/wicconvert.golden・guest/wicwrap.golden) で測った。
//! - 変換器・切り抜き・向きの変換は画素を持たず、CopyPixels のたびに源を読む。源の画素や解像度を後から変えると、その値が見える。
//! - CopyPixels の拒み方は物ごとに違う ([`copied`])。拒んだときは何も書かない。
//! - 8 ビット未満の形式で行の終わりがバイトの途中なら、写しはバイトごとで、変換は終わりのバイトの残りのビットを変えない。

use sake_num::{Absent, OrAbsent};
use std::rc::Rc;

use sake_image::{Format, Held, Palette, Rect, Shrink, Size};

use super::incoming::copy;
use super::{Listed, Windowscodecs};
use super::bitmap::{self, Pixels};
use super::cases::WindowscodecsCase;
use super::converter::{Converter, converted};
use super::foreign;
use super::frame;
use super::format::{DONT_CARE, guid_of};
use super::objects::{Facts, Halt, Object, given, object, object_mut, read, set_palette_at, settled, write};
use super::hresult::code;
use super::flow::Tap;
use super::objects::Face;
use sake_image::Container;
use sake_windowscodecs_core::buffer::{Lines, wide_enough};
use sake_windowscodecs_core::rect::{Words, clipped, extent, inside, turned};
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::{Grid, Tail, last_byte};
use super::scaler::State;
use super::transform::Turning;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 源の大きさ・形式・解像度。
///
/// # 契約
/// - 拒む: 初期化していない変換器は WRONGSTATE、ほかの初期化していない物は NOTINITIALIZED。絵の源でない物は `NotWicObject` で止まる
/// - 後: 源をたどって求めた値 @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn facts(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Facts, Halt> {
    // 上の物が読む源をたどって、ゲストの作った物に着くこともある。
    if ctx.dll().objects.kind_ref(this).is_none() {
        return Err(unsupported(api, WindowscodecsCase::ForeignSource).into());
    }
    match object(ctx, api, this)? {
        Object::Bitmap(bitmap) => {
            let resolution = match bitmap.pixels {
                Pixels::Held(_) | Pixels::Section { .. } | Pixels::View(_) | Pixels::Guest(_) => bitmap.resolution,
                Pixels::Pending(source) => facts(ctx, api, source)?.resolution,
            };
            Ok(Facts { size: bitmap.size, format: bitmap.format, resolution })
        }
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            Ok(Facts { format: ready.conversion.to(), ..facts(ctx, api, ready.source)? })
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            Ok(Facts { size: clipper.rect.size, ..facts(ctx, api, clipper.source)? })
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            let under = facts(ctx, api, turner.source)?;
            let [x0, x1, y0, y1] = under.resolution;
            let resolution = if turner.turn.swaps() { [y0, y1, x0, x1] } else { under.resolution };
            Ok(Facts { size: turner.turn.size(under.size), resolution, ..under })
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            Ok(Facts { size: scaling.scaler.size(), format: scaling.scaler.format(), ..facts(ctx, api, scaling.source)? })
        }
        Object::Decoder(_) => Ok(frame::facts_of(frame::shot(ctx, api, this)?)),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// ゲームの流れの PNG・BMP・JPEG の絵なら、その入れ物。写すたびに流れを読むので、上に重ねた物は CopyPixels を呼んで読ませる。
///
/// # 契約
/// - 後: ゲームの流れのデコーダーの絵で、入れ物が PNG・BMP・JPEG ならその入れ物、他は `None` @test(sake::guests wicstconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表に無ければ偽)
pub(super) fn streamed(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Option<Container> {
    let objects = &ctx.dll().objects;
    let Some(Object::Decoder(decoding)) = objects.kind_ref(this) else { return None };
    let Some(Face::Frame(_)) = objects.face_at(this) else { return None };
    let container = decoding.file.container;
    (matches!(decoding.tap, Tap::Guest(_)) && matches!(container, Container::Png | Container::Bmp | Container::Jpeg)).then_some(container)
}

/// WIC の物が、ゲストの作った源を読むか。読む物の上に重ねた物は、ゲストの作った源の上と同じに、仮想関数の表を通して呼ぶ。
///
/// # 契約
/// - 後: ゲストの作った源の上の切り抜き・向きの変換・大きさの変換・変換器・ビットマップなら真 @test(sake::guests wicstack::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表に無ければ偽)
pub(super) fn reads_guest(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    let objects = &ctx.dll().objects;
    let mut at = this;
    loop {
        match objects.kind_ref(at) {
            Some(Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_)) => return true,
            Some(Object::Bitmap(bitmap)) => return bitmap.guest().is_some(),
            Some(Object::Converter(Converter::Ready(ready))) => {
                if objects.kind_ref(ready.source).is_none() {
                    return true;
                }
                at = ready.source;
            }
            Some(Object::Decoder(_)) => return streamed(ctx, at).is_some(),
            // ゲームの流れの JPEG の絵の上の大きさの変換と向きの変換は、写すたびに流れを読む。
            Some(Object::Scaler(State::Ready(scaling))) => return streamed(ctx, scaling.source).is_some(),
            Some(Object::Turner(Turning::Ready(turner))) => return streamed(ctx, turner.source).is_some(),
            Some(Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Converter(Converter::New | Converter::Refused(_) | Converter::Broken(_) | Converter::RefusedOutside(_) | Converter::BrokenOutside(_) | Converter::BrokenInked(_)) | Object::Clipper(_) | Object::Turner(Turning::New | Turning::Refused(_)) | Object::Scaler(State::New | State::Refused(_)) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_)) | None => return false,
        }
    }
}

/// 源が WIC のビットマップか。重ねた物は、そのビットマップの画素を行ごとでなく、要る矩形を一度の CopyPixels で読む
/// (ロックする。wicstackb.golden、wicstackm.golden)。
///
/// # 契約
/// - 後: ビットマップなら、写していないものも真 (読みの途中で写しても答えは変わらない) @test(sake::guests wicstackb::the_default_host_matches_windows) @test(sake::guests wicstackm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表に無ければ偽)
pub(super) fn locks(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Bitmap(_) | Object::GuestBitmap(_)))
}

/// ゲストが源として渡したポインタの、大きさ・形式・解像度。
///
/// # 契約
/// - 拒む: WIC の物でないポインタは `ForeignSource` で止まる。ほかは [`facts`] と同じ
/// - 後: 源の [`facts`] @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn outside(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Facts, Halt> {
    if ctx.dll().objects.kind_ref(this).is_none() || super::foreign::view::source_of(ctx, this).is_some() {
        return Err(unsupported(api, WindowscodecsCase::ForeignSource).into());
    }
    facts(ctx, api, this)
}

/// ゲストが源として渡したポインタの、大きさ・形式・解像度。形式を先に部品の表で引く (向きの変換と大きさの変換)。
///
/// # 契約
/// - 拒む: まだ形式の決まらない大きさの変換は `ComponentNotFound` (部品の表を引く)。ほかは [`outside`] と同じ
/// - 後: 源の [`facts`] @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 部品の表を引いたことを覚える
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Facts, Halt>)]
pub(super) fn looked_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Facts, Halt> {
    if matches!(ctx.dll().objects.kind_ref(this), Some(Object::Scaler(State::New))) {
        super::factory::looked_up(ctx, Listed::Everything)?;
        return Err(Refusal::ComponentNotFound.into());
    }
    outside(ctx, api, this)
}

/// 源のパレット。
///
/// # 契約
/// - 拒む: パレットを持たなければ PALETTEUNAVAILABLE。初期化していない物は [`facts`] と同じ
/// - 後: 源をたどって求めたパレット。遅れて写すビットマップは先に写す @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Palette, Halt>)]
pub(super) fn palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Palette, Halt> {
    let next = match object(ctx, api, this)? {
        Object::Bitmap(bitmap) => {
            if matches!(bitmap.pixels, Pixels::Pending(_)) {
                bitmap::load(ctx, api, this)?;
                return palette(ctx, api, this);
            }
            return bitmap.palette.clone().ok_or(Refusal::PaletteUnavailable.into());
        }
        Object::Converter(converter) => {
            let shown = converter.ready()?.palette.clone();
            return match shown {
                super::converter::Shown::Source(source) => palette(ctx, api, source),
                super::converter::Shown::Given(given) => super::objects::palette_at(ctx, api, given),
                super::converter::Shown::Own(own) => Ok(own),
                super::converter::Shown::None => Err(Refusal::PaletteUnavailable.into()),
            };
        }
        Object::Clipper(clipper) => clipper.as_ref().ok_or(Refusal::NotInitialized)?.source,
        Object::Turner(turner) => turner.ready()?.source,
        Object::Decoder(_) => return frame::shot(ctx, api, this)?.palette.clone().ok_or(Refusal::PaletteUnavailable.into()),
        Object::Scaler(_) => return Err(Refusal::PaletteUnavailable.into()),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => return Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => return Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    };
    palette(ctx, api, next)
}

/// 詰めた行の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rows {
    /// 行ごとに詰めた画素。
    pub bytes: Vec<u8>,
    /// 行の終わりのバイトの、画素の無いビットも写したものか。偽なら、写し先のそのビットは変えない。
    pub whole: bool,
}

/// 一行のバイト数。
///
/// # 契約
/// - 拒む: 番目に収まらなければ VALUEOVERFLOW
/// - 後: 詰めた一行のバイト数 @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (拒む)
pub(super) fn row_len(format: Format, width: u32) -> Result<usize, Refusal> {
    usize::try_from(format.row_bytes(width)).map_err(|_| Refusal::ValueOverflow)
}

/// 源の矩形の画素を読む。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: 書く据え付けの間のビットマップは ALREADYLOCKED
/// - 後: 源をたどって読んだ、詰めた行の画素。大きさの変換は源を一行ずつ読み、前の写しの行を使い回す @test(sake::guests wicweave::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    match object(ctx, api, this)? {
        Object::Bitmap(bitmap) => {
            if let Pixels::View(source) = bitmap.pixels {
                return rows(ctx, api, source, rect);
            }
            if bitmap.guest().is_some() {
                return Err(unsupported(api, WindowscodecsCase::ForeignSource).into());
            }
            bitmap::rows(ctx, api, this, rect)
        }
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            let (source, from, to) = (ready.source, ready.conversion.from(), ready.conversion.to());
            if from == to {
                return rows(ctx, api, source, rect);
            }
            converted(ctx, api, this, rect)
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            let (source, part) = (clipper.source, clipper.rect.part(rect).ok_or(Refusal::InvalidArgument)?);
            rows(ctx, api, source, part)
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            let (source, turn) = (turner.source, turner.turn);
            let under = facts(ctx, api, source)?;
            let part = turn.source(under.size, rect).ok_or(Refusal::InvalidArgument)?;
            let read = rows(ctx, api, source, part)?;
            if turn.keeps() {
                return Ok(read);
            }
            Ok(Rows { bytes: turn.pixels(under.format, part.size, &read.bytes), whole: false })
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            let (source, shrink, scaler) = (scaling.source, scaling.shrink, Rc::clone(&scaling.scaler));
            // 絵を読む物が答えと同じ大きさで渡せるなら、計算をせず、矩形を一度に写す。
            if scaling.direct {
                let read = frame::rows(ctx, api, source, rect, shrink)?;
                return Ok(Rows { bytes: scaler.converted(rect.size.width, &read.bytes), whole: false });
            }
            let part = scaler.part(rect, &scaling.held).ok_or(Refusal::InvalidArgument)?;
            let mut read = Vec::new();
            let mut refused = Ok(());
            for at in part.reads() {
                let line = if shrink == Shrink::Whole { rows(ctx, api, source, at) } else { frame::rows(ctx, api, source, at, shrink) };
                match line {
                    Ok(line) => read.push(line.bytes),
                    Err(halt) => {
                        refused = Err(halt);
                        break;
                    }
                }
            }
            let Object::Scaler(State::Ready(scaling)) = object_mut(ctx, api, this)? else { return Err(state("大きさの変換").into()) };
            // 源が途中で断った写しの後は、何も使い回さない。
            if refused.is_err() {
                scaling.held = Held::default();
            }
            refused?;
            Ok(Rows { bytes: part.pixels(&mut scaling.held, read), whole: false })
        }
        Object::Decoder(_) => frame::rows(ctx, api, this, rect, Shrink::Whole),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// CopyPixels の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Buffer {
    /// 行の幅。
    pub(super) stride: u32,
    /// バイト数。
    pub(super) size: u32,
}

impl Buffer {
    /// 形式 `format` の大きさ `extent` の画素が入ること (行の幅、大きさの順に見る)。
    ///
    /// # 契約
    /// - 拒む: 行の幅が足りなければ `InvalidArgument`、大きさが足りなければ `InsufficientBuffer`
    /// - 後: 全ての行が入る @kani(wic_buffers_hold_the_rows) @test(sake::guests wicedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    pub(super) fn holds(self, format: Format, extent: Size) -> Result<(), Refusal> {
        let row = format.row_bytes(extent.width);
        wide_enough(row, self.stride)?;
        Lines { row, stride: self.stride, height: extent.height }.long_enough(self.size)
    }
}

/// 源 `this` の拒み方で確かめた矩形。`words` が `None` なら絵の全体。
///
/// # 契約
/// - 拒む: 源の種類ごとに、負の値・空・はみ出しを VALUEOVERFLOW か E_INVALIDARG で断る
/// - 後: 源の大きさに収まる空でない矩形 @test(sake::guests wicedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
fn placed(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, words: Words) -> Result<Rect, Halt> {
    match object(ctx, api, this)? {
        Object::Bitmap(bitmap) => match bitmap.pixels {
            Pixels::View(source) => placed(ctx, api, source, words),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::Guest(_) => Ok(inside(words, bitmap.size)?),
        },
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() != ready.conversion.to() {
                extent(words)?;
            }
            placed(ctx, api, ready.source, words)
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            Ok(clipped(words, clipper.rect.size)?)
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            extent(words)?;
            let under = facts(ctx, api, turner.source)?.size;
            placed(ctx, api, turner.source, turned(words, turner.turn, under))?;
            Ok(inside(words, turner.turn.size(under))?)
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            Ok(clipped(words, scaling.scaler.size())?)
        }
        Object::Decoder(_) => Ok(clipped(words, frame::shot(ctx, api, this)?.size)?),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// CopyPixels の引数を物の順に確かめ、読む矩形を決める。`None` なら読む行が無い (S_OK)。
///
/// # 契約
/// - 拒む: 物の種類ごとの順の、最初の拒み
/// - 後: 絵に収まる矩形。読む行が無ければ `None` @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub(super) fn asked(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, words: Words, buffer: Buffer) -> Result<Option<Rect>, Halt> {
    let format = facts(ctx, api, this)?.format;
    let Buffer { stride, size } = buffer;
    match object(ctx, api, this)? {
        // 矩形、据え付け、行の幅、大きさの順。
        Object::Bitmap(bitmap) => {
            if let Pixels::View(source) = bitmap.pixels {
                return asked(ctx, api, source, words, buffer);
            }
            let rect = placed(ctx, api, this, words)?;
            bitmap.readable()?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 矩形、行の幅、大きさの順。
        Object::Clipper(_) | Object::Scaler(_) | Object::Decoder(_) => {
            let rect = placed(ctx, api, this, words)?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 同じ形式の変換器は源の CopyPixels そのもの。ほかは幅と高さの符号、行の幅、大きさ、源の矩形の順。
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() == ready.conversion.to() {
                return asked(ctx, api, ready.source, words, buffer);
            }
            buffer.holds(format, extent(words)?)?;
            placed(ctx, api, ready.source, words).map(Some)
        }
        // 幅と高さの符号、大きさ、源の矩形、行の幅 (縦横を入れ替えるなら見ない) の順。
        Object::Turner(turner) => {
            let turn = turner.ready()?.turn;
            let extent = extent(words)?;
            let row = format.row_bytes(extent.width);
            Lines { row, stride, height: extent.height }.long_enough(size)?;
            if extent.height == 0 && !turn.swaps() && !turn.keeps() {
                return Ok(None);
            }
            let rect = placed(ctx, api, this, words)?;
            if !turn.swaps() {
                wide_enough(row, stride)?;
            }
            Ok(Some(rect))
        }
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
    }
}

/// 詰めた一行を置き場の `at` に書く。`whole` でなければ、終わりのバイトの画素の無いビットは置き場のまま。
///
/// # 契約
/// - 拒む: 読めないか書けなければ access violation の答え
/// - 後: 行を書いた @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8], (Format, u32), bool) -> Result<(), Halt>)]
pub(super) fn pasted(ctx: &mut Ctx<'_, '_, Windowscodecs>, at: Va, line: &[u8], (format, width): (Format, u32), whole: bool) -> Result<(), Halt> {
    let kept = !sake_image::last_mask(format, width);
    if whole || kept == 0 {
        return write(ctx, at, line);
    }
    let row = row_len(format, width)?;
    let end = last_byte(row).ok_or(state("行の長さ"))?;
    let [old] = read::<[u8; 1]>(ctx, Va::new(Grid { at: at.get(), stride: 0 }.shifted(end).at))?;
    let mut line = line.to_vec();
    if let Some(last) = line.last_mut() {
        *last = Tail { old, kept }.over(*last);
    }
    write(ctx, at, &line)
}

/// [`copy_pixels`] の中身。
///
/// # 契約
/// - 拒む: [`copy_pixels`] の拒むもの
/// - 後: 置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Buffer, Va) -> Result<(), Halt>)]
fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICBitmapSource::CopyPixels";
    let Facts { size, format, .. } = facts(ctx, API, this)?;
    given(out)?;
    let words = words_at(ctx, rect, size)?;
    let Some(rect) = asked(ctx, API, this, words, buffer)? else { return Ok(()) };
    // JPEG は、置き場の終わりが番地の終わりを越える大きさだと、読みも書きもしない。
    if frame::is_jpeg(ctx, this) && (Grid { at: out.get(), stride: buffer.stride }).overruns(buffer.size) {
        return Ok(());
    }
    let rows = rows(ctx, API, this, rect)?;
    laid(ctx, &rows, (format, rect.size.width), (out, buffer.stride))
}

/// 読んだ行を、行の幅 `stride` の置き場 `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 行ごとに置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn laid(ctx: &mut Ctx<'_, '_, Windowscodecs>, rows: &Rows, (format, width): (Format, u32), (out, stride): (Va, u32)) -> Result<(), Halt> {
    let row = row_len(format, width)?;
    let placed = Grid { at: out.get(), stride };
    for (y, line) in (0..).zip(rows.bytes.chunks(row.max(1))) {
        pasted(ctx, Va::new(placed.row(y)), line, (format, width), rows.whole)?;
    }
    Ok(())
}

/// 引数の WICRect の語。NULL なら絵の全体。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 矩形の四つの語 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, Size) -> Result<[i32; 4], Halt>)]
pub(super) fn words_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, rect: Va, whole: Size) -> Result<Words, Halt> {
    let [x, y, width, height] = if rect.get() == 0 { [0, 0, whole.width, whole.height] } else { read::<[u32; 4]>(ctx, rect)? };
    Ok([x.cast_signed(), y.cast_signed(), width.cast_signed(), height.cast_signed()])
}

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: [`foreign::answered`] の答え。他の物なら `None` @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, foreign::Call) -> Result<Option<Reply>, End>)]
fn guest(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: foreign::Call) -> Result<Option<Reply>, End> {
    match foreign::answered(ctx, this, call) {
        Ok(reply) => Ok(reply),
        Err(Halt::Answer(reply)) => Ok(Some(reply)),
        Err(Halt::End(end)) => Err(end),
    }
}

/// IWICBitmapSource::GetSize。
///
/// # 契約
/// - 拒む: 絵の源でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG (JPEG の絵だけは何も書かずに S_OK)、初期化していない物は [`facts`] の答え。他は幅と高さを書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_size(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, width, height): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapSource::GetSize";
    if let Some(reply) = guest(ctx, this.0, foreign::Call::Size(width, height))? {
        return Ok(reply);
    }
    if frame::is_jpeg(ctx, this.0) && (width.get() == 0 || height.get() == 0) {
        frame::shot(ctx, API, this.0)?;
        return Ok(Reply::Return(S_OK));
    }
    settled(given(width).and(given(height)).and_then(|()| facts(ctx, API, this.0)).and_then(|facts| {
        write(ctx, width, &facts.size.width.to_le_bytes())?;
        write(ctx, height, &facts.size.height.to_le_bytes())
    }))
}

/// IWICBitmapSource::GetPixelFormat。
///
/// # 契約
/// - 拒む: 絵の源でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、初期化していない物は [`facts`] の答え (大きさの変換だけは GUID_WICPixelFormatDontCare か、補間を断ったときの形式で S_OK)。他は形式の GUID を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapSource::GetPixelFormat";
    if let Some(reply) = guest(ctx, this.0, foreign::Call::PixelFormat(out))? {
        return Ok(reply);
    }
    if let (true, Object::Scaler(state)) = (out.get() != 0, object(ctx, API, this.0)?) {
        let guid = state.format().map(guid_of).absent(Absent::Unset, DONT_CARE);
        return settled(write(ctx, out, &guid));
    }
    settled(given(out).and_then(|()| facts(ctx, API, this.0)).and_then(|facts| write(ctx, out, &guid_of(facts.format))))
}

/// IWICBitmapSource::GetResolution。
///
/// # 契約
/// - 拒む: 絵の源でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、初期化していない物は [`facts`] の答え。他は横と縦の解像度 (double) を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_resolution(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    if let Some(reply) = guest(ctx, this.0, foreign::Call::Resolution(across, down))? {
        return Ok(reply);
    }
    settled(given(across).and(given(down)).and_then(|()| facts(ctx, "IWICBitmapSource::GetResolution", this.0)).and_then(|facts| {
        let [x0, x1, y0, y1] = facts.resolution;
        write(ctx, across, &double(x0, x1))?;
        write(ctx, down, &double(y0, y1))
    }))
}

/// 二つの語の double のバイト。
///
/// # 契約
/// - 後: 小さい桁の語から並べた 8 バイト @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
const fn double(low: u32, high: u32) -> [u8; 8] {
    let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), high.to_le_bytes());
    [a, b, c, d, e, f, g, h]
}

/// IWICBitmapSource::CopyPalette。
///
/// # 契約
/// - 拒む: 絵の源でない物と、パレットでないポインタなら `End`
/// - 後: パレットの NULL は E_INVALIDARG、源がパレットを持たなければ PALETTEUNAVAILABLE、初期化していない物は [`palette`] の答え。他はパレットの中身を源のパレットにして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapSource::CopyPalette";
    if let Some(reply) = guest(ctx, this.0, foreign::Call::Palette(out.get()))? {
        return Ok(reply);
    }
    // 初期化していない切り抜きと向きの変換は、出力先が NULL でも NOTINITIALIZED。
    if matches!(object(ctx, API, this.0)?, Object::Clipper(None) | Object::Turner(Turning::New | Turning::Refused(_))) {
        return Ok(Reply::Return(code(Refusal::NotInitialized)));
    }
    settled(given(out).and_then(|()| palette(ctx, API, this.0)).and_then(|palette| set_palette_at(ctx, API, out.get(), palette)))
}

/// IWICBitmapSource::CopyPixels。
///
/// # 契約
/// - 拒む: 絵の源でない物なら `End`。矩形を読めないか置き場に書けなければ access violation
/// - 後: 引数の拒みは [`asked`] の順。他は矩形の画素を `stride` おきに書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn copy_pixels(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, rect, stride, size, out): (ComObject, Va, DataLength, DataLength, Va)) -> Result<Reply, End> {
    if let Some(reply) = guest(ctx, this.0, foreign::Call::Pixels(rect, stride.0, size.0, out.get()))? {
        return Ok(reply);
    }
    let buffer = Buffer { stride: stride.0, size: size.0 };
    match copy::started(ctx, this.0, rect, buffer, out) {
        Ok(Some(reply)) | Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
        Ok(None) => settled(copied(ctx, this.0, rect, buffer, out)),
    }
}
