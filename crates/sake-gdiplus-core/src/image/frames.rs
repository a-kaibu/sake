//! GIF のコマとプロパティ、コマの次元を数える関数 (guest/gdipfrm.golden、gdipfrn、gdipfro)。

use sake_gdiplus_rules::frames::{Count, Dimension, Item, Origin, Selected};
use sake_gdiplus_rules::loaded::RawFormat;
use sake_gdiplus_rules::status::Status;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{GpImage, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::{State, keyed};
use crate::image::leave::lost;
use crate::image::sheets::Sheet;
use crate::image::sole::{self, Job, Waiting};
use crate::objects::answer;

fn unmeasured_frame() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredFrame.into())
}

/// 絵のコマの持ち方。コマを持たない GIF は断る。
fn origin(sheet: &Sheet) -> Result<Origin, Halt> {
    match sheet.raw {
        RawFormat::Memory => Ok(Origin::Memory),
        RawFormat::Bmp | RawFormat::Jpeg | RawFormat::Png => Ok(Origin::Still),
        RawFormat::Gif => sheet.animation.as_ref().map(|animation| Origin::Gif(animation.count)).ok_or_else(unmeasured_frame),
    }
}

/// 最後のエラーを 0 にする答え。
const fn cleared(status: Status) -> Answer {
    let mut answered = answer(status);
    answered.error = Some(WinError::SUCCESS);
    answered
}

/// `guid` の番地の次元。
fn dimension(guest: &mut Guest<'_>, guid: Va) -> Result<Dimension, Halt> {
    let bytes = guest.read_vec(guid, 16)?;
    let mut words = [0; 4];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Dimension::of(words).ok_or_else(unmeasured_frame)
}

/// `GdipImageGetFrameDimensionsCount(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: どれかが NULL なら InvalidParameter、他は 1 を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn dimension_count(mut state: State<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Err(status) = keyed(state.images, state.sheets, image.0)? {
        return Ok(answer(status));
    }
    state.guest.write(out, &1_u32.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipImageGetFrameDimensionsList(絵, 出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、コマを持たない GIF は `UnmeasuredFrame`、書けなければ access violation
/// - 後: どれかが NULL なら InvalidParameter、数が 1 でなければ Win32Error、他は次元の GUID を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn dimension_list(mut state: State<'_>, (image, out, count): (GpImage, Va, Number)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let origin = match keyed(state.images, state.sheets, image.0)? {
        Ok((_, sheet)) => origin(sheet)?,
        Err(status) => return Ok(answer(status)),
    };
    if count.0 != 1 {
        return Ok(answer(Status::Win32Error));
    }
    state.guest.write(out, &origin.dimension().words().map(u32::to_le_bytes).concat())?;
    Ok(answer(Status::Ok))
}

/// `GdipImageGetFrameCount(絵, 次元, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、時間とページの他の次元は `UnmeasuredFrame`、読み書きできなければ access violation
/// - 後: 絵が NULL なら InvalidParameter、次元か出力先が NULL なら Win32Error、他は [`Origin::count`] @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn frame_count(mut state: State<'_>, (image, guid, out): (GpImage, Va, Va)) -> Result<Answer, Halt> {
    let origin = match keyed(state.images, state.sheets, image.0)? {
        Ok((_, sheet)) => origin(sheet)?,
        Err(status) => return Ok(answer(status)),
    };
    if guid.get() == 0 || out.get() == 0 {
        return Ok(answer(Status::Win32Error));
    }
    let (frames, status) = match origin.count(dimension(&mut state.guest, guid)?) {
        Count::Frames(frames) => (Some(frames), Status::Ok),
        Count::Untouched => (None, Status::Win32Error),
        Count::Zeroed => (Some(0), Status::Win32Error),
    };
    if let Some(frames) = frames {
        state.guest.write(out, &frames.to_le_bytes())?;
    }
    Ok(answer(status))
}

/// `GdipImageSelectActiveFrame(絵, 次元, 番目)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、[`Origin::select`] の測っていない物と、書いた GIF と貸し出している GIF のコマを替えることは `UnmeasuredFrame`
/// - 後: 絵か次元が NULL なら InvalidParameter。GIF の番目が範囲の外なら Win32Error、他はそのコマの画素にして Ok。GIF の初めの呼び出しと替えた呼び出しは最後のエラーを 0 にする @test(sake::guests gdipfrm::the_default_host_matches_windows) @test(sake::guests gdipfrn::the_default_host_matches_windows)
pub struct SelectFrame;

impl Operation for SelectFrame {
    type Args = (GpImage, Va, Index);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Waiting;

    fn start(mut state: State<'_>, (image, guid, index): Self::Args) -> Result<Step<Allocate, Waiting>, Halt> {
        if guid.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let (key, sheet) = match keyed(state.images, state.sheets, image.0)? {
            Ok(found) => found,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let origin = origin(sheet)?;
        let (first, written, loaned) = (!sheet.selected, sheet.written, sheet.loan.is_some());
        let selected = origin.select(dimension(&mut state.guest, guid)?, index.0);
        let gif = matches!(origin, Origin::Gif(_));
        if gif && let Some(sheet) = state.sheets.held.get_mut(&key) {
            sheet.selected = true;
        }
        match selected {
            Selected::Kept if gif => Ok(Step::Done(cleared(Status::Ok))),
            Selected::Kept => Ok(Step::Done(answer(Status::Ok))),
            Selected::Failed if gif && first => Ok(Step::Done(cleared(Status::Win32Error))),
            Selected::Failed => Ok(Step::Done(answer(Status::Win32Error))),
            Selected::Unmeasured => Err(unmeasured_frame()),
            Selected::Frame(_) if written || loaned => Err(unmeasured_frame()),
            Selected::Frame(index) => sole::begin(state, image.0, Job::Frame { index }),
        }
    }

    fn resume(state: State<'_>, next: Waiting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Waiting>, Halt> {
        sole::finish(state, next, reply)
    }
}

/// `sheet` の画素を `index` 番目のコマにする。
pub(crate) fn place_frame(guest: &mut Guest<'_>, sheet: &mut Sheet, index: u32) -> Result<Answer, Halt> {
    let plane = sheet.plane;
    let frame = sheet.animation.as_ref().and_then(|animation| animation.frames.get(sake_num::host_len(index))).ok_or_else(|| Halt::Broken(lost()))?;
    for (y, row) in (0..plane.height).zip(frame.chunks(plane.span(plane.width).max(1))) {
        guest.write(sole::place(&plane, 0, y), row)?;
    }
    sheet.cached = false;
    Ok(cleared(Status::Ok))
}

/// プロパティを持つ絵。
struct Properties {
    items: Vec<Item>,
    /// GIF のプロパティを初めて読むか。
    first: bool,
}

impl Properties {
    /// 最後のエラーも答える。
    const fn answer(&self, status: Status) -> Answer {
        if self.first { cleared(status) } else { answer(status) }
    }
}

/// 絵 `image` のプロパティを読む。BMP とメモリの絵は持たない。
fn properties(state: &mut State<'_>, image: u32) -> Result<Result<Properties, Status>, Halt> {
    let (key, sheet) = match keyed(state.images, state.sheets, image)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let (items, first) = match (sheet.raw, &sheet.animation) {
        (RawFormat::Memory | RawFormat::Bmp, _) => (Vec::new(), false),
        (RawFormat::Gif, Some(animation)) => (animation.items.clone(), !sheet.cached),
        (RawFormat::Gif, None) | (RawFormat::Jpeg | RawFormat::Png, _) => return Err(Halt::Refused(GdiplusCase::UnmeasuredProperty.into())),
    };
    if first && let Some(sheet) = state.sheets.held.get_mut(&key) {
        sheet.cached = true;
    }
    Ok(Ok(Properties { items, first }))
}

/// `GdipGetPropertyCount(絵, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、JPEG と PNG は `UnmeasuredProperty`、書けなければ access violation
/// - 後: どれかが NULL なら InvalidParameter、他は数を書いて Ok。GIF を初めて読む呼び出しは最後のエラーを 0 にする @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_count(mut state: State<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    let found = match properties(&mut state, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(found.answer(Status::InvalidParameter));
    }
    let count = u32::try_from(found.items.len()).map_err(|_| Halt::Broken(lost()))?;
    state.guest.write(out, &count.to_le_bytes())?;
    Ok(found.answer(Status::Ok))
}

/// `GdipGetPropertyIdList(絵, 数, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL か、数が違えば InvalidParameter、他は番号を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_ids(mut state: State<'_>, (image, count, out): (GpImage, Number, Va)) -> Result<Answer, Halt> {
    let found = match properties(&mut state, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 || u32::try_from(found.items.len()) != Ok(count.0) {
        return Ok(found.answer(Status::InvalidParameter));
    }
    let ids: Vec<u8> = found.items.iter().flat_map(|item| item.id.to_le_bytes()).collect();
    state.guest.write(out, &ids)?;
    Ok(found.answer(Status::Ok))
}

/// `GdipGetPropertyItemSize(絵, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL なら InvalidParameter、番号が無ければ PropertyNotFound、他は大きさを書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_size(mut state: State<'_>, (image, id, out): (GpImage, Number, Va)) -> Result<Answer, Halt> {
    let found = match properties(&mut state, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(found.answer(Status::InvalidParameter));
    }
    let Some(size) = found.items.iter().find(|item| item.id == id.0).and_then(Item::size) else { return Ok(found.answer(Status::PropertyNotFound)) };
    state.guest.write(out, &size.to_le_bytes())?;
    Ok(found.answer(Status::Ok))
}

/// `GdipGetPropertyItem(絵, 番号, 大きさ, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL なら InvalidParameter、番号が無ければ PropertyNotFound、大きさが違えば GenericError、他は項目を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_item(mut state: State<'_>, (image, id, size, out): (GpImage, Number, Number, Va)) -> Result<Answer, Halt> {
    let found = match properties(&mut state, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(found.answer(Status::InvalidParameter));
    }
    let Some(item) = found.items.iter().find(|item| item.id == id.0) else { return Ok(found.answer(Status::PropertyNotFound)) };
    let Some(bytes) = item.bytes(out.get()).filter(|_| item.size() == Some(size.0)) else { return Ok(found.answer(Status::GenericError)) };
    state.guest.write(out, &bytes)?;
    Ok(found.answer(Status::Ok))
}
