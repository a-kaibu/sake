//! 源の行を作る。

use super::*;

/// 詰めた行の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rows {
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
pub(crate) fn row_len(format: Format, width: u32) -> Result<usize, Refusal> {
    usize::try_from(format.row_bytes(width)).map_err(|_| Refusal::ValueOverflow)
}

/// 源の矩形の画素を読む。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: 書く据え付けの間のビットマップは ALREADYLOCKED
/// - 後: 源をたどって読んだ、詰めた行の画素。大きさの変換は源を一行ずつ読み、前の写しの行を使い回す @test(sake::guests wicweave::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(crate) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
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
