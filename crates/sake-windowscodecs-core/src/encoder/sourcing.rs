//! IWICBitmapFrameEncode::WriteSource。源は WIC の物で、画素を一行ずつ読むのと流れへ書くのは殻に頼む。
//!
//! 全て Windows 実機 (guest/wicencsrc.golden) で測った。
//! - 決めていない大きさは矩形 (無ければ源) の大きさ、形式は源の形式から決まる形式、解像度は源の解像度になる。この三つは、
//!   矩形を断るときも残る。
//! - 矩形の幅は絵の幅に切り詰め、絵の幅に足りないか源の幅を越えれば SOURCERECTDOESNOTMATCHDIMENSIONS。
//! - 書く行は、矩形の高さ・源の残りの高さ・絵の残りの行の一番小さい数。残りが無ければ何もせず S_OK。
//! - 見出しは、最初の行を読む前に書く。

use sake_image::bmp_write::{Row, row_bytes};
use sake_image::{Conversion, Format, Rect, Size, jpeg_write, png_write};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use crate::answering::{Stop, given, settled, stepped};
use crate::cases::WindowscodecsCase;
use crate::format::{format_of, guid_of};
use crate::refusal::Refusal;
use crate::source::{facts, reads_guest};

use super::asking::{Next, Notice, State, Stepped, Supplied, Wanted, finished, mismatched, unmeasured};
use super::bmp::{self, headed};
use super::{Chosen, Container, Draft};

#[cfg(test)]
mod tests;

/// 書いている途中の呼び出し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Job {
    /// エンコーダー。
    encoder: u32,
    /// 源。
    source: u32,
    /// 源の矩形の左端。
    left: u32,
    /// 次に読む源の行。
    top: u32,
    /// 残りの行の数。
    rows: u32,
}

/// 呼び出しの矩形 (WICRect)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// WriteSource が画素を読み替えられる形式。Windows の出力を測ったものに限る。
fn measured(format: Format) -> Result<Format, Halt> {
    match format {
        Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 => Ok(format),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Alpha8 | Format::Index(_) => {
            Err(Halt::Refused(WindowscodecsCase::EncoderSource.into()))
        }
    }
}

/// 源の画素から、書き出す形式の画素にする方法。
enum Convert {
    /// 同じ形式なので、そのまま。
    Same,
    /// 読み替える。
    By(Conversion),
}

impl Convert {
    /// 幅 `width` の一行 `line` を、`out` にする。
    fn row(&self, width: u32, line: &[u8], out: &mut [u8]) {
        match self {
            Convert::Same => out.iter_mut().zip(line).for_each(|(to, &from)| *to = from),
            Convert::By(conversion) => conversion.row(width, line, out),
        }
    }
}

/// パレットの無い形式。PNG は、同じ形式ならどれもそのまま書く。
const fn plain(format: Format) -> bool {
    !matches!(format, Format::Index(_))
}

/// JPEG の書き手への読み替えのうち、Windows の出力を測ったもの。
const fn jpeg_measured(from: Format, to: Format) -> bool {
    match to {
        Format::Gray8 => matches!(from, Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16),
        Format::Bgr24 => matches!(from, Format::Bgr555 | Format::Bgr565 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb48 | Format::Rgba64),
        _ => false,
    }
}

/// 源の形式 `from` の画素を、書き出す形式 `to` にする方法。
fn conversion(from: Format, to: Chosen) -> Result<Convert, Halt> {
    let unmeasured = || Halt::Refused(WindowscodecsCase::EncoderSource.into());
    let to_format = format_of(to.guid()).ok_or_else(unmeasured)?;
    if matches!(to, Chosen::Png(_) | Chosen::Jpeg(_)) && from == to_format && plain(from) {
        return Ok(Convert::Same);
    }
    if matches!(to, Chosen::Jpeg(_)) {
        if !jpeg_measured(from, to_format) {
            return Err(unmeasured());
        }
        return Conversion::new(from, None, to_format, None).map(Convert::By).map_err(|_| unmeasured());
    }
    let to_format = measured(to_format)?;
    Conversion::new(measured(from)?, None, to_format, None).map(Convert::By).map_err(|_| unmeasured())
}

/// 書き出す画素の形式。決めていなければ源の形式 `from` から決まる形式。
fn chosen(container: Container, set: Option<Chosen>, from: Format) -> Result<Chosen, Halt> {
    if let Some(pixel) = set {
        return Ok(pixel);
    }
    if !plain(from) {
        return Err(Halt::Refused(WindowscodecsCase::EncoderSource.into()));
    }
    Ok(Chosen::negotiated(container, guid_of(from)))
}

/// 絵の大きさ。決めていなければ呼び出しの矩形の大きさ。
fn sized(set: Option<Size>, asked: Asked) -> Result<Size, Halt> {
    if let Some(size) = set {
        return Ok(size);
    }
    let length = |side: i32| u32::try_from(side).map_err(|_| unmeasured());
    Ok(Size { width: length(asked.width)?, height: length(asked.height)? })
}

/// 源の解像度の double の二語ずつを、`container` が覚える解像度にする。書かないなら `None`。
fn density(container: Container, [x_low, x_high, y_low, y_high]: [u32; 4]) -> Option<[u32; 2]> {
    let [x, y] = [(x_low, x_high), (y_low, y_high)].map(|(low, high)| {
        let [a, b, c, d] = low.to_le_bytes();
        let [e, f, g, h] = high.to_le_bytes();
        f64::from_le_bytes([a, b, c, d, e, f, g, h])
    });
    match container {
        Container::Bmp => Some([x, y].map(|per_inch| bmp::per_metre(per_inch).absent(Absent::Omitted, 0))),
        Container::Png => Some([png_write::per_metre(x)?, png_write::per_metre(y)?]),
        Container::Jpeg => Some([jpeg_write::density(x)?.into(), jpeg_write::density(y)?.into()]),
    }
}

/// 幅 `width` の絵に、源の大きさ `source` の矩形 `asked` を書くときの、源の左端と上端と行の数。
///
/// # 契約
/// - 拒む: 幅が絵の幅に足りないか源からはみ出せば SOURCERECTDOESNOTMATCHDIMENSIONS。源の下の端から下の矩形は `None`
/// - 後: 行の数は矩形の高さと源の残りの高さの小さいほう @test(a_rectangle_is_cut_to_the_picture)
fn placed(asked: Asked, source: Size, width: u32) -> Result<Option<Rect>, Refusal> {
    let mismatch = Refusal::SourceRectMismatch;
    let (x, y) = (u32::try_from(asked.x).map_err(|_| mismatch)?, u32::try_from(asked.y).map_err(|_| mismatch)?);
    let taken = u32::try_from(asked.width).map_err(|_| mismatch)?.min(width);
    if taken != width || x.checked_add(taken).is_none_or(|end| end > source.width) {
        return Err(mismatch);
    }
    let Ok(height) = u32::try_from(asked.height) else { return Ok(None) };
    if y >= source.height {
        return Ok(None);
    }
    Ok(Some(Rect { x, y, size: Size { width, height: height.min(source.height.saturating_sub(y)) } }))
}

/// `job` の次の行を頼むか、残りが無ければ終える。
fn next_row(state: &mut State<'_>, job: Job) -> Stepped {
    // 形式を初めて決める呼び出しの最後のエラーは、SetPixelFormat と同じく 0。
    if job.rows == 0 {
        let png = state.encoding(job.encoder)?.container == Container::Png;
        return Ok(Step::Ask(Wanted::Notice(Notice::Format), Next::Noticed(png.then_some(Notice::Rows))));
    }
    let draft = state.encoding(job.encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
    let width = draft.size.ok_or_else(mismatched)?.width;
    let rect = Rect { x: job.left, y: job.top, size: Size { width, height: 1 } };
    Ok(Step::Ask(Wanted::Row { source: job.source, rect }, Next::Read(job)))
}

/// 源から読んだ一行 `line` を、書き出す形式にして書く。
fn sourced(state: &mut State<'_>, job: Job, line: &[u8]) -> Stepped {
    let from = facts(state.objects, job.source).map_err(|_| mismatched())?.format;
    let encoding = state.encoding(job.encoder)?;
    let tap = encoding.sink().map_err(|_| mismatched())?;
    let draft = encoding.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
    let (Some(size), Some(pixel)) = (draft.size, draft.pixel) else { return Err(mismatched()) };
    let convert = conversion(from, pixel)?;
    match pixel {
        Chosen::Bmp(pixel) => {
            let (layout, _) = headed(size, pixel, draft.density.absent(Absent::Unset, [0, 0]), &draft.colors).map_err(|_| mismatched())?;
            let pitch = row_bytes(Row { width: size.width, bits: u32::from(pixel.bits()) }).ok_or_else(mismatched)?;
            let mut out = vec![0; sake_num::host_len(layout.row)];
            convert.row(size.width, line, &mut out);
            pixel.store(&mut out);
            out.resize(sake_num::host_len(pitch), 0);
            let below = u64::from(size.height.saturating_sub(draft.written).saturating_sub(1));
            let at = below.saturating_mul(u64::from(pitch)).saturating_add(u64::from(layout.offset));
            Ok(Step::Ask(Wanted::Emit { tap, header: Vec::new(), at, bytes: out }, Next::Sourced(job)))
        }
        Chosen::Png(_) | Chosen::Jpeg(_) => {
            let mut out = vec![0; pixel.row(size.width).ok_or_else(mismatched)?];
            convert.row(size.width, line, &mut out);
            let bytes = pixel.fed(draft, out)?;
            if bytes.is_empty() {
                return advanced(state, job);
            }
            let wanted = pixel.sent(draft, tap, bytes);
            Ok(Step::Ask(wanted, Next::Sourced(job)))
        }
    }
}

/// 一行を書いた後、次の行へ進む。
fn advanced(state: &mut State<'_>, job: Job) -> Stepped {
    let draft = state.encoding(job.encoder)?.stage().and_then(|stage| stage.draft()).map_err(|_| mismatched())?;
    draft.failed = false;
    draft.written = draft.written.saturating_add(1);
    next_row(state, Job { top: job.top.saturating_add(1), rows: job.rows.saturating_sub(1), ..job })
}

/// IWICBitmapFrameEncode::WriteSource。
pub struct WriteSource;

impl Operation for WriteSource {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵でない物は `NotWicObject`、ゲストの呼び出しを経る源は `ForeignSource`、測っていない形式と矩形は止まる。読めなければ
    ///   access violation
    /// - 後: Initialize の前は NOTINITIALIZED、Commit の後は WRONGSTATE、源の NULL と空の矩形は E_INVALIDARG、源の拒みはその答え
    ///   (この順)。ほかはモジュールの通り、行を一つずつ頼む @test(sake::guests wicencsrc::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::sourcing::tests::a_bitmap_source_is_written_row_by_row)
    fn start(mut state: State<'_>, (this, source, rect): Self::Args) -> Stepped {
        let (encoder, encoding) = state.owner(this.0)?;
        let open = encoding.stage().and_then(|stage| stage.draft().map(|_| ()));
        if let Err(refusal) = open.and_then(|()| given(source.0)) {
            return settled(Err(Stop::Refused(refusal))).map(Step::Done);
        }
        let asked = if rect.get() == 0 {
            None
        } else {
            let [x, y, width, height] = state.guest.words::<4>(rect)?.map(u32::cast_signed);
            if width == 0 || height == 0 {
                return settled(Err(Stop::Refused(Refusal::InvalidArgument))).map(Step::Done);
            }
            if width < 0 || height < 0 {
                return Err(unmeasured());
            }
            Some(Asked { x, y, width, height })
        };
        if reads_guest(state.objects, source.0) {
            return Err(Halt::Refused(WindowscodecsCase::ForeignSource.into()));
        }
        let told = match facts(state.objects, source.0) {
            Ok(told) => told,
            Err(unread) => return settled(Err(Stop::from(unread))).map(Step::Done),
        };
        let asked = if let Some(asked) = asked {
            asked
        } else {
            let whole = |length: u32| i32::try_from(length).map_err(|_| unmeasured());
            Asked { x: 0, y: 0, width: whole(told.size.width)?, height: whole(told.size.height)? }
        };
        let (_, encoding) = state.owner(this.0)?;
        let container = encoding.container;
        let tap = encoding.sink();
        let planned = tap.map_err(Stop::Refused).and_then(|tap| {
            let draft: &mut Draft = encoding.stage()?.draft()?;
            if draft.failed {
                return Err(Refusal::StreamWrite.into());
            }
            let pixel = chosen(container, draft.pixel, told.format)?;
            conversion(told.format, pixel)?;
            let size = sized(draft.size, asked)?;
            if size.width.max(size.height) > container.largest_side() {
                return Err(unmeasured().into());
            }
            if draft.written == 0 && draft.density.is_none() {
                draft.density = density(container, told.resolution);
            }
            (draft.size, draft.pixel) = (Some(size), Some(pixel));
            let Some(part) = placed(asked, told.size, size.width)? else { return Err(unmeasured().into()) };
            let rows = part.size.height.min(size.height.saturating_sub(draft.written));
            // BMP は最初の行を読む前に見出しを書く。PNG と JPEG の書き出しは、行がそろった区切りごと。
            let head = match pixel {
                Chosen::Bmp(pixel) => {
                    let (layout, head) = headed(size, pixel, draft.density.absent(Absent::Unset, [0, 0]), &draft.colors)?;
                    (draft.written == 0 && rows != 0).then_some((u64::from(layout.offset), head))
                }
                Chosen::Png(_) | Chosen::Jpeg(_) => None,
            };
            Ok((tap, Job { encoder, source: source.0, left: part.x, top: part.y, rows }, head))
        });
        stepped(planned.and_then(|(tap, job, head)| {
            let Some((at, header)) = head else { return Ok(next_row(&mut state, job)?) };
            Ok(Step::Ask(Wanted::Emit { tap, header, at, bytes: Vec::new() }, Next::Headed(job)))
        }))
    }

    /// # 契約
    /// - 後: 読んだ行を読み替えて下から置き、書いた行を数えて次の行へ進む @test(sake::guests wicencsrc::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::sourcing::tests::a_bitmap_source_is_written_row_by_row)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Headed(job), Supplied::Done) => next_row(&mut state, job),
            (Next::Read(job), Supplied::Row(line)) => sourced(&mut state, job, &line),
            (Next::Sourced(job), Supplied::Done) => advanced(&mut state, job),
            (Next::Sourced(job), Supplied::Lost) => {
                state.encoding(job.encoder)?.lost = true;
                advanced(&mut state, job)
            }
            (Next::Noticed(None), Supplied::Done) => Ok(finished()),
            (Next::Noticed(Some(notice)), Supplied::Done) => Ok(Step::Ask(Wanted::Notice(notice), Next::Noticed(None))),
            _ => Err(mismatched()),
        }
    }
}
