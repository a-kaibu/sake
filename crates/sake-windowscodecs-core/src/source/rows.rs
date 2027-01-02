//! 源の矩形の画素を、源を重ねた物をたどって作る。
//! 自分のブロックのビットマップの画素と、絵の画素を読むことは実行に触れるので、[`Pictures`] に頼む。

use std::rc::Rc;

use sake_image::{Errors, Held, Rect, Shrink, Size};
use sake_num::{Absent, OrAbsent as _};

use super::pixels::row_len;
use super::{Unread, facts};
use crate::bitmap::Pixels;
use crate::converting::{Converter, Ready};
use crate::grid::lines;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::scaling::{Scaling, State};
use crate::source::Objects;

#[cfg(test)]
mod tests;

/// 詰めた行の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rows {
    /// 行ごとに詰めた画素。
    pub bytes: Vec<u8>,
    /// 行の終わりのバイトの、画素の無いビットも写したものか。偽なら、写し先のそのビットは変えない。
    pub whole: bool,
}

/// 画素を作れない訳。
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped<E> {
    /// 源が答えられない。
    Unread(Unread),
    /// 物の状態が手順と合わない。
    Broken(&'static str),
    /// [`Pictures`] の失敗。
    Host(E),
}

impl<E> From<Refusal> for Stopped<E> {
    fn from(refusal: Refusal) -> Self {
        Self::Unread(Unread::Refused(refusal))
    }
}

impl<E> From<Unread> for Stopped<E> {
    fn from(unread: Unread) -> Self {
        Self::Unread(unread)
    }
}

/// 画素を持つ物。
pub trait Pictures {
    /// 読む失敗。
    type Error;

    /// 物の表。
    fn objects(&mut self) -> &mut Objects;

    /// 自分のブロックを持つビットマップ `this` の矩形の画素。
    ///
    /// # Errors
    ///
    /// 読めない。
    fn bitmap(&mut self, this: u32, rect: Rect) -> Result<Rows, Self::Error>;

    /// `shrink` に縮めた絵 `this` の矩形の画素。
    ///
    /// # Errors
    ///
    /// 読めない。
    fn frame(&mut self, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Self::Error>;
}

/// 進む先。
type Read<P> = Result<Rows, Stopped<<P as Pictures>::Error>>;

/// 源の矩形の画素を読む。
///
/// # Errors
///
/// 源が答えられないか、読めない。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: 書く据え付けの間のビットマップは ALREADYLOCKED
/// - 後: 源をたどって読んだ、詰めた行の画素。大きさの変換は源を一行ずつ読み、前の写しの行を使い回す @test(sake::guests wicweave::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::rows::tests::a_clipper_reads_its_part_of_the_source)
pub fn rows<P: Pictures>(host: &mut P, this: u32, rect: Rect) -> Read<P> {
    match host.objects().kind_ref(this).ok_or(Unread::Stranger)? {
        Object::Bitmap(bitmap) => {
            if let Pixels::View(source) = bitmap.pixels {
                return rows(host, source, rect);
            }
            if bitmap.guest().is_some() {
                return Err(Unread::Foreign.into());
            }
            host.bitmap(this, rect).map_err(Stopped::Host)
        }
        Object::Converter(converter) => {
            let ready = converter.ready()?;
            let (source, from, to) = (ready.source, ready.conversion.from(), ready.conversion.to());
            if from == to {
                return rows(host, source, rect);
            }
            converted(host, this, rect)
        }
        Object::Clipper(clipper) => {
            let clipper = clipper.as_ref().ok_or(Refusal::NotInitialized)?;
            let (source, part) = (clipper.source, clipper.rect.part(rect).ok_or(Refusal::InvalidArgument)?);
            rows(host, source, part)
        }
        Object::Turner(turner) => {
            let turner = turner.ready()?;
            let (source, turn) = (turner.source, turner.turn);
            let under = facts(host.objects(), source)?;
            let part = turn.source(under.size, rect).ok_or(Refusal::InvalidArgument)?;
            let read = rows(host, source, part)?;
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
                let read = host.frame(source, rect, shrink).map_err(Stopped::Host)?;
                return Ok(Rows { bytes: scaler.converted(rect.size.width, &read.bytes), whole: false });
            }
            let part = scaler.part(rect, &scaling.held).ok_or(Refusal::InvalidArgument)?;
            let mut read = Vec::new();
            let mut refused = Ok(());
            for at in part.reads() {
                let line = if shrink == Shrink::Whole { rows(host, source, at) } else { host.frame(source, at, shrink).map_err(Stopped::Host) };
                match line {
                    Ok(line) => read.push(line.bytes),
                    Err(stop) => {
                        refused = Err(stop);
                        break;
                    }
                }
            }
            let scaling = scaling_at(host, this)?;
            // 源が途中で断った写しの後は、何も使い回さない。
            if refused.is_err() {
                scaling.held = Held::default();
            }
            refused?;
            Ok(Rows { bytes: part.pixels(&mut scaling.held, read), whole: false })
        }
        Object::Decoder(_) => host.frame(this, rect, Shrink::Whole).map_err(Stopped::Host),
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Err(Unread::Foreign.into()),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Err(Unread::Stranger.into()),
    }
}

/// 初期化した大きさの変換 `this`。
fn scaling_at<P: Pictures>(host: &mut P, this: u32) -> Result<&mut Scaling, Stopped<P::Error>> {
    match host.objects().kind_mut(this) {
        Some(Object::Scaler(State::Ready(scaling))) => Ok(scaling),
        _ => Err(Stopped::Broken("大きさの変換")),
    }
}

/// 初期化した変換器 `this`。
fn ready<P: Pictures>(host: &mut P, this: u32) -> Result<&mut Ready, Stopped<P::Error>> {
    match host.objects().kind_mut(this) {
        Some(Object::Converter(Converter::Ready(ready))) => Ok(ready),
        _ => Err(Stopped::Broken("画素の形式の変換器")),
    }
}

/// 変換器 `this` の矩形の画素を、源から読んで変える。
///
/// 値をそのまま写す変換なら、行の端のビットも源のまま。誤差を散らす変換は源を一行ずつ読み、続きでない行からなら、始めの行から
/// 矩形の幅でたどり直す。源を読む途中で止まったら、それまでの行の誤差は残る。
fn converted<P: Pictures>(host: &mut P, this: u32, rect: Rect) -> Read<P> {
    let taken = ready(host, this)?;
    let (source, conversion) = (taken.source, Rc::clone(&taken.conversion));
    if conversion.copies() {
        return rows(host, source, rect);
    }
    let Rect { x, y, size: Size { width, height } } = rect;
    let (read, write) = (row_len(conversion.from(), width)?, row_len(conversion.to(), width)?);
    let mut bytes = Vec::new();
    if !conversion.carries() {
        let under = rows(host, source, rect)?;
        let mut errors = Errors::default();
        for (row, down) in under.bytes.chunks(read.max(1)).zip(y..) {
            let start = bytes.len();
            bytes.extend(std::iter::repeat_n(0, write));
            if let Some(target) = bytes.get_mut(start..) {
                conversion.row(&mut errors, sake_image::Run { x, y: down, width }, row, target);
            }
        }
        return Ok(Rows { bytes, whole: false });
    }
    let lead = conversion.lead(&ready(host, this)?.errors, y).absent(Absent::NotFound, y);
    for down in lead..lines(Rect { x, y, size: Size { width, height } }).end {
        let left = if down < y { 0 } else { x };
        let under = rows(host, source, Rect { x: left, y: down, size: Size { width, height: 1 } })?;
        let start = bytes.len();
        if down >= y {
            bytes.extend(std::iter::repeat_n(0, write));
        }
        let target = bytes.get_mut(start..).absent_default(Absent::PastEnd);
        conversion.row(&mut ready(host, this)?.errors, sake_image::Run { x: left, y: down, width }, &under.bytes, target);
    }
    Ok(Rows { bytes, whole: false })
}
