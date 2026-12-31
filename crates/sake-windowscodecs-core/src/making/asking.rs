//! 源に聞くことと、その答えを受けた続き。

use sake_image::{Format, Palette, Rect, Size};
use sake_winapi::invoke::{Argument, Returned};

use super::{
    ADD_REF, COPY_PALETTE, E_NOINTERFACE, GET_PIXEL_FORMAT, GET_RESOLUTION, GET_SIZE, IID_CONVERTING, Next, Part, QUERY_INTERFACE, State, Stepped,
    Wanted, called, copying, done, failed, misplaced,
};
use crate::answering::foreign;
use crate::buffer::aligned;
use crate::cases::WindowscodecsCase;
use crate::guestly::{format_in, size_in};
use crate::object::Object;
use crate::rect::{Wish, cut};
use crate::refusal::Refusal;
use crate::turned;

use super::types::{Chosen, Copying, Start};
use sake_winapi::step::{Halt, Step};

/// GetPixelFormat を聞く。
pub(super) fn formatted(state: &mut State<'_>, source: u32, next: Next) -> Stepped {
    called(&mut state.guest, source, GET_PIXEL_FORMAT, vec![Argument::Block(vec![0; 16])], next)
}

/// GetSize を聞く。
fn sized(state: &mut State<'_>, source: u32, next: Next) -> Stepped {
    called(&mut state.guest, source, GET_SIZE, vec![Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])], next)
}

/// 変換の元のインターフェイスを尋ねる。源が WIC の物なら、尋ねた後の続きをそのまま行う。
pub(super) fn converting(state: &mut State<'_>, start: Start) -> Stepped {
    let source = start.source;
    if state.objects.kind_ref(source).is_some() {
        return queried(state, start, &Returned { value: E_NOINTERFACE, blocks: Vec::new() });
    }
    let args = vec![Argument::Block(IID_CONVERTING.to_vec()), Argument::Block(vec![0; 4])];
    called(&mut state.guest, source, QUERY_INTERFACE, args, Next::Query(start))
}

/// GetResolution の答え: 横と縦の double の語。
fn resolution_in(returned: &Returned) -> Result<[u32; 4], Halt> {
    let [across, down] = returned.blocks.as_slice() else { return Err(foreign()) };
    let words = |bytes: &[u8]| -> Result<[u32; 2], Halt> {
        let (words, _) = bytes.as_chunks::<4>();
        let [low, high] = words else { return Err(foreign()) };
        Ok([u32::from_le_bytes(*low), u32::from_le_bytes(*high)])
    };
    let [x0, x1] = words(across)?;
    let [y0, y1] = words(down)?;
    Ok([x0, x1, y0, y1])
}

/// 大きさ `under` の源から写す矩形。全体の作り方は源の全体、矩形の作り方は [`cut`]。終わりが大きすぎる矩形は `None`、
/// 源の外か空の矩形は `InvalidArgument`。
fn chosen(part: Part, under: Size) -> Result<Option<Rect>, Refusal> {
    let Part::Cut { x, y, width, height } = part else { return Ok(Some(under.full())) };
    match (cut(Wish { start: x, count: width }, under.width), cut(Wish { start: y, count: height }, under.height)) {
        (Err(Refusal::InvalidArgument), _) | (_, Err(Refusal::InvalidArgument)) => Err(Refusal::InvalidArgument),
        (Ok((x, width)), Ok((y, height))) => Ok(Some(Rect { x, y, size: Size { width, height } })),
        _ => Ok(None),
    }
}

/// 始めの形式を聞いた後。
fn format_told(state: &mut State<'_>, start: Start, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(done(returned.value));
    }
    // 写していないビットマップは、0 の作り方では形式を聞いた後でそのまま返す。
    if matches!(start.part, Part::Whole(0)) && matches!(state.objects.kind_ref(start.source), Some(Object::GuestBitmap(_))) {
        state.objects.add_ref(start.source, foreign())?;
        state.guest.write(sake_winapi::guest::Va::new(start.out), &start.source.to_le_bytes())?;
        return Ok(done(0));
    }
    if matches!(start.part, Part::Whole(1)) {
        let object = Box::new(Object::GuestBitmap(crate::foreign::Lazy { source: start.source }));
        return Ok(Step::Ask(Wanted::Object { drop: 0, object }, Next::Made { add_ref: Some(start.source), out: start.out }));
    }
    converting(state, start)
}

/// 変換の元のインターフェイスを尋ねた後。
fn queried(state: &mut State<'_>, start: Start, returned: &Returned) -> Stepped {
    if !failed(returned.value) {
        // 成功の答えで何も渡さない源は E_INVALIDARG。
        return match returned.blocks.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
            Some(true) => Err(Refusal::InvalidArgument.into()),
            Some(false) => Err(Halt::Refused(WindowscodecsCase::ForeignInterface.into()).into()),
            None => Err(misplaced()),
        };
    }
    if matches!(start.part, Part::Whole(option) if option > 2) {
        return Err(Refusal::InvalidArgument.into());
    }
    sized(state, start.source, Next::Size(start))
}

/// 二度目の形式を聞いた後。
fn formatted_again(state: &mut State<'_>, chosen: Chosen, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(done(returned.value));
    }
    let format = format_in(returned)?;
    let rect = chosen.rect.ok_or(Refusal::ValueOverflow)?;
    let stride = aligned(format.row_bytes(rect.size.width))?;
    turned::bounded(format, rect.size, stride)?;
    let args = vec![Argument::Block(vec![0; 8]), Argument::Block(vec![0; 8])];
    called(&mut state.guest, chosen.start.source, GET_RESOLUTION, args, Next::Resolution(chosen, format))
}

/// 解像度を聞いた後。
fn resolved(state: &State<'_>, chosen: Chosen, format: Format, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(done(returned.value));
    }
    let Chosen { start, rect } = chosen;
    let rect = rect.ok_or_else(misplaced)?;
    if rect.size.width == 0 || rect.size.height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    let fill = match start.part {
        Part::Fill(fill) => Some(fill),
        Part::Whole(_) | Part::Cut { .. } => None,
    };
    let copying = Copying {
        source: start.source,
        out: start.out,
        rect,
        format,
        resolution: resolution_in(returned)?,
        palette: 0,
        fill,
        view: matches!(start.part, Part::Whole(0)),
    };
    if !matches!(format, Format::Index(_)) {
        return copying::copy(state, copying);
    }
    let object = Box::new(Object::Palette(Palette::default()));
    Ok(Step::Ask(Wanted::Object { drop: 0, object }, Next::Palette(copying)))
}

/// 作ったパレットの物に、源の色を写させる。
pub(super) fn palette(state: &mut State<'_>, copying: Copying) -> Stepped {
    called(&mut state.guest, copying.source, COPY_PALETTE, vec![Argument::Value(copying.palette)], Next::Colors(copying))
}

/// 源の参照を一つ足す呼び出し。答えは見ない。
pub(super) fn add_ref(state: &mut State<'_>, source: u32) -> Stepped {
    called(&mut state.guest, source, ADD_REF, Vec::new(), Next::Ended)
}

/// 源を呼んで戻った続き。
pub(super) fn returned(state: &mut State<'_>, next: Next, returned: &Returned) -> Stepped {
    match next {
        Next::Format(start) => format_told(state, start, returned),
        Next::Query(start) => queried(state, start, returned),
        Next::Size(start) => {
            if failed(returned.value) {
                return Ok(done(returned.value));
            }
            let chosen = Chosen { start, rect: chosen(start.part, size_in(returned)?)? };
            match start.part {
                Part::Whole(_) | Part::Fill(_) => formatted(state, start.source, Next::Again(chosen)),
                Part::Cut { .. } => sized(state, start.source, Next::Resized(chosen)),
            }
        }
        Next::Resized(chosen) => {
            if failed(returned.value) {
                return Ok(done(returned.value));
            }
            formatted(state, chosen.start.source, Next::Again(chosen))
        }
        Next::Again(chosen) => formatted_again(state, chosen, returned),
        Next::Resolution(chosen, format) => resolved(state, chosen, format, returned),
        Next::Colors(copying) => {
            if failed(returned.value) {
                return Ok(Step::Ask(Wanted::Release { palette: copying.palette, block: 0 }, Next::Failed(returned.value)));
            }
            copying::copy(state, copying)
        }
        Next::Pixels(copying, held) => copying::finished(state, copying, held, returned.value),
        Next::Released(fill) => Ok(Step::Ask(Wanted::Use(fill), Next::Ended)),
        Next::Ended => Ok(done(0)),
        Next::Palette(_) | Next::Placed(_) | Next::Made { .. } | Next::Failed(_) | Next::Filled { .. } | Next::Discarded(_) => Err(misplaced()),
    }
}
