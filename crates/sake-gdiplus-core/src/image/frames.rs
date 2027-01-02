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
        RawFormat::Icon => Err(unmeasured_frame()),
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
    Dimension::of(guest.read::<16>(guid)?).ok_or_else(unmeasured_frame)
}

/// 絵 `image` の番号とコマの持ち方。
fn animated(state: &State<'_>, image: u32) -> Result<Result<(u32, Origin), Status>, Halt> {
    match keyed(state.images, state.sheets, image)? {
        Ok((key, sheet)) => Ok(Ok((key, origin(sheet)?))),
        Err(status) => Ok(Err(status)),
    }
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
    let (_, origin) = match animated(&state, image.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if count.0 != 1 {
        return Ok(answer(Status::Win32Error));
    }
    state.guest.write(out, &origin.dimension().guid())?;
    Ok(answer(Status::Ok))
}

/// `GdipImageGetFrameCount(絵, 次元, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、時間とページの他の次元は `UnmeasuredFrame`、読み書きできなければ access violation
/// - 後: 絵が NULL なら InvalidParameter、次元か出力先が NULL なら Win32Error、他は [`Origin::count`] @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn frame_count(mut state: State<'_>, (image, guid, out): (GpImage, Va, Va)) -> Result<Answer, Halt> {
    let (_, origin) = match animated(&state, image.0)? {
        Ok(found) => found,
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
        let (key, origin) = match animated(&state, image.0)? {
            Ok(found) => found,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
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

/// 絵 `image` のプロパティに `ask` を尋ね、GIF を初めて読んだなら最後のエラーを 0 にする。
fn asked(mut state: State<'_>, image: u32, ask: impl FnOnce(&mut State<'_>, &[Item]) -> Result<Status, Halt>) -> Result<Answer, Halt> {
    let found = match properties(&mut state, image)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let status = ask(&mut state, &found.items)?;
    Ok(if found.first { cleared(status) } else { answer(status) })
}

/// 絵 `image` のプロパティを読む。BMP とメモリの絵は持たない。
fn properties(state: &mut State<'_>, image: u32) -> Result<Result<Properties, Status>, Halt> {
    let (key, sheet) = match keyed(state.images, state.sheets, image)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let (items, first) = match (sheet.raw, &sheet.animation) {
        (RawFormat::Memory | RawFormat::Bmp, None) => (Vec::new(), false),
        (RawFormat::Memory | RawFormat::Bmp, Some(animation)) => (animation.items.clone(), false),
        (RawFormat::Gif, Some(animation)) => (animation.items.clone(), !sheet.cached),
        (RawFormat::Gif, None) | (RawFormat::Jpeg | RawFormat::Png | RawFormat::Icon, _) => return Err(Halt::Refused(GdiplusCase::UnmeasuredProperty.into())),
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
pub fn property_count(state: State<'_>, (image, out): (GpImage, Va)) -> Result<Answer, Halt> {
    asked(state, image.0, |state, items| {
        if out.get() == 0 {
            return Ok(Status::InvalidParameter);
        }
        let count = u32::try_from(items.len()).map_err(|_| Halt::Broken(lost()))?;
        state.guest.write(out, &count.to_le_bytes())?;
        Ok(Status::Ok)
    })
}

/// `GdipGetPropertyIdList(絵, 数, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL か、数が違えば InvalidParameter、他は番号を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_ids(state: State<'_>, (image, count, out): (GpImage, Number, Va)) -> Result<Answer, Halt> {
    asked(state, image.0, |state, items| {
        if out.get() == 0 || u32::try_from(items.len()) != Ok(count.0) {
            return Ok(Status::InvalidParameter);
        }
        let ids: Vec<u8> = items.iter().flat_map(|item| item.id.to_le_bytes()).collect();
        state.guest.write(out, &ids)?;
        Ok(Status::Ok)
    })
}

/// `GdipGetPropertyItemSize(絵, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL なら InvalidParameter、番号が無ければ PropertyNotFound、他は大きさを書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_size(state: State<'_>, (image, id, out): (GpImage, Number, Va)) -> Result<Answer, Halt> {
    asked(state, image.0, |state, items| {
        if out.get() == 0 {
            return Ok(Status::InvalidParameter);
        }
        let Some(size) = items.iter().find(|item| item.id == id.0).and_then(Item::size) else { return Ok(Status::PropertyNotFound) };
        state.guest.write(out, &size.to_le_bytes())?;
        Ok(Status::Ok)
    })
}

/// `GdipGetPropertyItem(絵, 番号, 大きさ, 出力先)`。
///
/// # 契約
/// - 拒む: [`property_count`] と同じ
/// - 後: 絵か出力先が NULL なら InvalidParameter、番号が無ければ PropertyNotFound、大きさが違えば GenericError、他は項目を書いて Ok @test(sake::guests gdipfro::the_default_host_matches_windows)
pub fn property_item(state: State<'_>, (image, id, size, out): (GpImage, Number, Number, Va)) -> Result<Answer, Halt> {
    asked(state, image.0, |state, items| {
        if out.get() == 0 {
            return Ok(Status::InvalidParameter);
        }
        let Some(item) = items.iter().find(|item| item.id == id.0) else { return Ok(Status::PropertyNotFound) };
        let Some(bytes) = item.bytes(out.get()).filter(|_| item.size() == Some(size.0)) else { return Ok(Status::GenericError) };
        state.guest.write(out, &bytes)?;
        Ok(Status::Ok)
    })
}
