//! CopyPixels の引数を、源をたどって受ける。

use sake_image::{Format, Rect, Size};

use super::{Objects, Unread, facts, shot};
use crate::bitmap::Pixels;
use crate::buffer::{Lines, wide_enough};
use crate::object::Object;
use crate::rect::{Words, clipped, extent, inside, turned};
use crate::refusal::Refusal;

/// CopyPixels の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// 行の幅。
    pub stride: u32,
    /// バイト数。
    pub size: u32,
}

impl Buffer {
    /// 形式 `format` の大きさ `extent` の画素が入ること (行の幅、大きさの順に見る)。
    ///
    /// # 契約
    /// - 拒む: 行の幅が足りなければ `InvalidArgument`、大きさが足りなければ `InsufficientBuffer`
    /// - 後: 全ての行が入る @kani(wic_buffers_hold_the_rows) @test(sake::guests wicedge::the_default_host_matches_windows)
    pub fn holds(self, format: Format, extent: Size) -> Result<(), Refusal> {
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
pub fn placed(objects: &Objects, this: u32, words: Words) -> Result<Rect, Unread> {
    match objects.kind_ref(this).ok_or(Unread::Stranger)? {
        Object::Bitmap(bitmap) => match bitmap.pixels {
            Pixels::View(source) => placed(objects, source, words),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::Guest(_) => Ok(inside(words, bitmap.size)?),
        },
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() != ready.conversion.to() {
                extent(words)?;
            }
            placed(objects, ready.source, words)
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            Ok(clipped(words, clipper.rect.size)?)
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            extent(words)?;
            let under = facts(objects, turner.source)?.size;
            placed(objects, turner.source, turned(words, turner.turn, under))?;
            Ok(inside(words, turner.turn.size(under))?)
        }
        Object::Scaler(scaling) => {
            let scaling = scaling.ready()?;
            Ok(clipped(words, scaling.scaler.size())?)
        }
        Object::Decoder(_) => Ok(clipped(words, shot(objects, this)?.size)?),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(Unread::Foreign),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Err(Unread::Stranger),
    }
}

/// CopyPixels の引数を物の順に確かめ、読む矩形を決める。`None` なら読む行が無い (S_OK)。
///
/// # 契約
/// - 拒む: 物の種類ごとの順の、最初の拒み
/// - 後: 絵に収まる矩形。読む行が無ければ `None` @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
pub fn asked(objects: &Objects, this: u32, words: Words, buffer: Buffer) -> Result<Option<Rect>, Unread> {
    let format = facts(objects, this)?.format;
    let Buffer { stride, size } = buffer;
    match objects.kind_ref(this).ok_or(Unread::Stranger)? {
        // 矩形、据え付け、行の幅、大きさの順。
        Object::Bitmap(bitmap) => {
            if let Pixels::View(source) = bitmap.pixels {
                return asked(objects, source, words, buffer);
            }
            let rect = placed(objects, this, words)?;
            bitmap.readable()?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 矩形、行の幅、大きさの順。
        Object::Clipper(_) | Object::Scaler(_) | Object::Decoder(_) => {
            let rect = placed(objects, this, words)?;
            buffer.holds(format, rect.size)?;
            Ok(Some(rect))
        }
        // 同じ形式の変換器は源の CopyPixels そのもの。ほかは幅と高さの符号、行の幅、大きさ、源の矩形の順。
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            if ready.conversion.from() == ready.conversion.to() {
                return asked(objects, ready.source, words, buffer);
            }
            buffer.holds(format, extent(words)?)?;
            placed(objects, ready.source, words).map(Some)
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
            let rect = placed(objects, this, words)?;
            if !turn.swaps() {
                wide_enough(row, stride)?;
            }
            Ok(Some(rect))
        }
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(Unread::Foreign),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Err(Unread::Stranger),
    }
}
