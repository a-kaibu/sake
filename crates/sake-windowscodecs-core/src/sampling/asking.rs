//! 源に聞くことと、その答えを受けた続き。

use sake_image::{Format, Palette, Size};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Halt, Step};

use super::reading::{copied, fits, rows, third, whole};
use super::types::{Asking, Colored, Next, Path, Start};
use super::{
    COPY_PALETTE, E_NOINTERFACE, GET_RESOLUTION, IID_CONVERTING, IID_TRANSFORM, QUERY_INTERFACE, State, Stepped, Wanted,
    done, misplaced, release,
};
use crate::answering::foreign;
use crate::cases::WindowscodecsCase;
use crate::guestly::{queried_of, ask_format, ask_size, called, failed, format_in, size_in};
use crate::object::Object;
use crate::refusal::Refusal;
use crate::source::locks;

/// 解像度を聞く。
pub(super) fn resolved(state: &mut State<'_>, asking: Asking) -> Stepped {
    let args = vec![Argument::Block(vec![0; 8]), Argument::Block(vec![0; 8])];
    called(&mut state.guest, (asking.start.source, state.word), GET_RESOLUTION, args, Next::Resolution(asking))
}

/// インターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねた後の続きをそのまま行う。
fn inquired(state: &mut State<'_>, source: u32, iid: [u8; 16], next: Next) -> Stepped {
    if state.objects.kind_ref(source).is_some() {
        return returned(state, next, &Returned { value: E_NOINTERFACE, blocks: Vec::new() });
    }
    let args = queried_of(state.word, iid);
    called(&mut state.guest, (source, state.word), QUERY_INTERFACE, args, next)
}

/// 源のパレットの CopyPalette を呼ぶ。渡したことのある物はもう一度渡し、無ければ物を作る。
pub(super) fn colored(state: &mut State<'_>, asking: Asking, at: Colored) -> Stepped {
    if asking.palette != 0 {
        return copy_palette(state, asking, at);
    }
    let object = Box::new(Object::Palette(Palette::default()));
    Ok(Step::Ask(Wanted::Object(object), Next::Made(asking, at)))
}

/// CopyPalette を呼ぶ。
fn copy_palette(state: &mut State<'_>, asking: Asking, at: Colored) -> Stepped {
    let next = match at {
        Colored::Early => Next::Early(asking),
        Colored::Palette => Next::Palette(asking),
        Colored::Passed => Next::Passed(asking),
    };
    called(&mut state.guest, (asking.start.source, state.word), COPY_PALETTE, vec![Argument::Value(asking.palette)], next)
}

/// パレットの物を作った後: CopyPalette を呼ぶ。
pub(super) fn made(state: &mut State<'_>, next: Next, address: u32) -> Stepped {
    let Next::Made(asking, at) = next else { return Err(misplaced()) };
    copy_palette(state, Asking { palette: address, ..asking }, at)
}

/// QueryInterface の成功の答えを断る。何も渡さない源には E_INVALIDARG。
fn declined(returned: &Returned) -> Result<(), crate::answering::Stop> {
    if failed(returned.value) {
        return Ok(());
    }
    match returned.blocks.get(1).map(|got| got.iter().all(|&byte| byte == 0)) {
        Some(true) => Err(Refusal::InvalidArgument.into()),
        Some(false) => Err(Halt::Refused(WindowscodecsCase::ForeignInterface.into()).into()),
        None => Err(foreign().into()),
    }
}

/// 源を呼んで戻った続き。
pub(super) fn returned(state: &mut State<'_>, next: Next, returned: &Returned) -> Stepped {
    match next {
        Next::First(start) => first(state, start, returned),
        Next::Asked(start, direct) => {
            declined(returned)?;
            ask_format(&mut state.guest, (start.source, state.word), Next::Second(start, direct))
        }
        Next::Second(start, direct) => second(state, start, direct, returned),
        Next::Converting(asking) => {
            declined(returned)?;
            ask_format(&mut state.guest, (asking.start.source, state.word), Next::Third(asking))
        }
        Next::Again(asking) => {
            declined(returned)?;
            resolved(state, asking)
        }
        Next::Copied(reading) => copied(state, reading, returned.value),
        Next::Early(asking) | Next::Size(asking) | Next::Resized(asking) | Next::Third(asking) | Next::Palette(asking) | Next::Passed(asking) | Next::Fourth(asking) | Next::Resolution(asking) => {
            if failed(returned.value) {
                return Ok(release(asking.palette, returned.value));
            }
            answered(state, next, asking, returned)
        }
        Next::Made(..) | Next::Whole(_) | Next::Rows(..) | Next::Done(_) => Err(misplaced()),
    }
}

/// 一度目の形式を聞いた後。
fn first(state: &mut State<'_>, start: Start, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(done(returned.value));
    }
    let direct = format_in(returned)? == Format::Bgr24;
    let iid = if direct { IID_CONVERTING } else { IID_TRANSFORM };
    inquired(state, start.source, iid, Next::Asked(start, direct))
}

/// 二度目の形式を聞いた後。
fn second(state: &mut State<'_>, start: Start, direct: bool, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(done(returned.value));
    }
    let format = format_in(returned)?;
    let path = match format {
        _ if direct => Path::Direct,
        Format::Bgr24 => Path::Through,
        Format::Cmyk32 => Path::Inked,
        Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Rgb24 | Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 | Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Index(_) => Path::Converted,
    };
    let asking = Asking { start, path, size: Size { width: 0, height: 0 }, wide: 0, high: 0, format, palette: 0, indexed: matches!(format, Format::Index(_)) };
    if direct && matches!(format, Format::Index(_)) {
        return colored(state, asking, Colored::Early);
    }
    ask_size(&mut state.guest, (start.source, state.word), Next::Size(asking))
}

/// パレットを持つ前の呼び出しを終えた後の、成功の答えの続き。
fn answered(state: &mut State<'_>, next: Next, asking: Asking, returned: &Returned) -> Stepped {
    let source = asking.start.source;
    match next {
        Next::Early(_) => ask_size(&mut state.guest, (source, state.word), Next::Size(asking)),
        Next::Size(_) => {
            let asking = Asking { size: size_in(returned)?, ..asking };
            match asking.path {
                Path::Direct => ask_size(&mut state.guest, (source, state.word), Next::Resized(asking)),
                Path::Through | Path::Inked => ask_format(&mut state.guest, (source, state.word), Next::Third(asking)),
                Path::Converted => inquired(state, source, IID_CONVERTING, Next::Converting(asking)),
            }
        }
        Next::Resized(_) => resized(state, asking, size_in(returned)?),
        Next::Third(_) => third(state, asking, format_in(returned)?),
        Next::Palette(_) => palette_told(state, asking),
        Next::Passed(_) => ask_format(&mut state.guest, (source, state.word), Next::Fourth(asking)),
        Next::Fourth(_) => {
            let format = format_in(returned)?;
            fits(format, asking.size, asking.size.width)?;
            resolved(state, Asking { format, ..asking })
        }
        Next::Resolution(_) => measured_fully(state, asking),
        Next::First(_) | Next::Asked(..) | Next::Second(..) | Next::Made(..) | Next::Converting(_) | Next::Again(_) | Next::Whole(_) | Next::Rows(..) | Next::Copied(_) | Next::Done(_) => Err(misplaced()),
    }
}

/// 二度目の大きさを聞いた後。
fn resized(state: &mut State<'_>, asking: Asking, Size { width: wide, height: high }: Size) -> Stepped {
    let asking = Asking { wide, high, ..asking };
    match asking.path {
        Path::Direct => ask_format(&mut state.guest, (asking.start.source, state.word), Next::Third(asking)),
        Path::Inked => inquired(state, asking.start.source, IID_TRANSFORM, Next::Again(asking)),
        Path::Converted => {
            fits(asking.format, asking.size, asking.wide)?;
            if matches!(asking.format, Format::Index(_)) { colored(state, asking, Colored::Palette) } else { resolved(state, asking) }
        }
        Path::Through => Err(misplaced()),
    }
}

/// パレットを聞いた後。
fn palette_told(state: &mut State<'_>, asking: Asking) -> Stepped {
    let Some(Object::Palette(colors)) = state.objects.kind_ref(asking.palette) else { return Err(foreign().into()) };
    match asking.path {
        Path::Converted | Path::Inked => {
            if colors.colors().is_empty() {
                return Err(Refusal::PaletteUnavailable.into());
            }
            resolved(state, asking)
        }
        Path::Direct | Path::Through => whole(asking),
    }
}

/// 解像度を聞いた後: 大きさを確かめて写す。
fn measured_fully(state: &mut State<'_>, asking: Asking) -> Stepped {
    let Size { width, height } = asking.size;
    let inside = match asking.path {
        Path::Direct => width <= asking.wide && height <= asking.high,
        Path::Through | Path::Inked | Path::Converted => true,
    };
    if width == 0 || height == 0 || !inside {
        return Err(Refusal::InvalidArgument.into());
    }
    match asking.path {
        Path::Direct | Path::Through => {
            if matches!(asking.format, Format::Index(_)) { colored(state, asking, Colored::Palette) } else { whole(asking) }
        }
        Path::Inked | Path::Converted => {
            if locks(state.objects, asking.start.source) { whole(asking) } else { rows(asking) }
        }
    }
}
