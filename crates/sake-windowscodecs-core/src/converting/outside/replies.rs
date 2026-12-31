//! 頼みの答えを受けた続き。

use super::finishing::{broke, broken, broken_inked, finished, holding, refused};
use super::*;
use crate::sampling;

/// 頼まれた変換が、源の色からパレットを選ぶか (パレットを渡さず、種類が中央値分割の、索引の形式への変換)。
const fn sampling_of(init: Init, to: Format) -> bool {
    matches!(to, Format::Index(_)) && init.asked.kind == 1 && init.asked.palette == 0
}

/// 変換の元のインターフェイスを尋ねる。
fn converting_from(state: &mut State<'_>, init: Init, first: Format, to: Format) -> Stepped {
    queried(state, init.source, IID_CONVERTING, Next::Bitmap(init, first, to))
}

/// 源の色を読み始める。パレットの物を作ってから、読みを頼む。
fn sample_colors(resume: Resume) -> Stepped {
    let Format::Index(_) = resume.to else { return Err(misplaced()) };
    Ok(Step::Ask(Wanted::Object(Box::new(Object::Palette(Palette::default()))), Next::Choosing(resume)))
}

/// 物を作った後。
pub(super) fn made(state: &mut State<'_>, next: Next, address: u32) -> Stepped {
    match next {
        Next::Choosing(resume) => {
            let Format::Index(depth) = resume.to else { return Err(misplaced()) };
            let resume = Resume { init: Init { chosen: address, ..resume.init }, ..resume };
            let count = u32::try_from(entries(depth)).map_err(|_| Refusal::ValueOverflow)?;
            let start = sampling::Start { this: address, source: resume.init.source, count, transparent: resume.clear };
            let size = (resume.first == Format::Cmyk32).then_some(resume.size);
            Ok(Step::Ask(Wanted::Sample { start, size }, Next::Colors(resume)))
        }
        Next::Source(plan, from, size) => {
            let step = Next::Palette { plan, from, size, palette: address };
            called(&mut state.guest, (plan.init.source, state.word), COPY_PALETTE, vec![Argument::Value(address)], step)
        }
        Next::Transform(_) | Next::First(_) | Next::Size(..) | Next::Target(..) | Next::Bitmap(..) | Next::Inking(_) | Next::Again(_) | Next::Sized(..) | Next::Palette { .. } | Next::Colored { .. } | Next::Clear(..) | Next::Inked(..) | Next::Measured(..) | Next::Turned(_) | Next::Colors(_) | Next::Ready(_) | Next::Holding { .. } => Err(misplaced()),
    }
}

/// 頼まれた形式を引いた後。
pub(super) fn format(state: &mut State<'_>, next: Next, found: Result<Format, u32>) -> Stepped {
    let Next::Target(init, size, first) = next else { return Err(misplaced()) };
    let to = match found {
        Ok(to) => to,
        Err(value) => return broken(state, init, value),
    };
    if first == to {
        return finished(state, init, size, (first, to), None);
    }
    // CMYK の源は、bgra32 にする準備をする。
    if first == Format::Cmyk32 {
        return ask_format(&mut state.guest, (init.source, state.word), Next::Inked(init, to));
    }
    if !sampling_of(init, to) {
        return converting_from(state, init, first, to);
    }
    if init.asked.threshold > 0.0 {
        return ask_format(&mut state.guest, (init.source, state.word), Next::Clear(init, first, to));
    }
    sample_colors(Resume { init, size, first, to, clear: false })
}

/// 源の色を読み終えた (`value` はその答え) 後。
pub(super) fn colors(state: &mut State<'_>, next: Next, value: u32) -> Stepped {
    let Next::Colors(resume) = next else { return Err(misplaced()) };
    let Resume { init, first, to, .. } = resume;
    if first != Format::Cmyk32 {
        return if failed(value) { broken(state, init, value) } else { converting_from(state, init, first, to) };
    }
    if failed(value) { broken_inked(state, init, value) } else { Ok(Step::Ask(Wanted::Inked, Next::Ready(resume))) }
}

/// 源の方法を呼んで戻った続き。
pub(super) fn returned(state: &mut State<'_>, next: Next, returned: &Returned) -> Stepped {
    let value = returned.value;
    match next {
        Next::Transform(init) => {
            alone(value)?;
            ask_format(&mut state.guest, (init.source, state.word), Next::First(init))
        }
        Next::First(init) => {
            if failed(value) {
                return refused(state, init, value);
            }
            let first = format_in(returned)?;
            ask_size(&mut state.guest, (init.source, state.word), Next::Size(init, first))
        }
        Next::Size(init, first) => {
            if failed(value) {
                return refused(state, init, value);
            }
            let size = size_in(returned)?;
            Ok(Step::Ask(Wanted::Format(init.format), Next::Target(init, size, first)))
        }
        Next::Clear(init, first, to) => {
            if failed(value) {
                return broken(state, init, value);
            }
            // 大きさは色を読む側が聞き直し、変換器の大きさは後の GetSize で決まる。
            let clear = clears(format_in(returned)?);
            sample_colors(Resume { init, size: Size { width: 0, height: 0 }, first, to, clear })
        }
        Next::Inked(init, to) => {
            if failed(value) {
                return broken(state, init, value);
            }
            let from = format_in(returned)?;
            ask_size(&mut state.guest, (init.source, state.word), Next::Measured(init, from, to))
        }
        Next::Measured(init, from, to) => {
            if failed(value) {
                return broken(state, init, value);
            }
            let size = size_in(returned)?;
            let resume = Resume { init, size, first: from, to, clear: init.asked.threshold > 0.0 };
            queried(state, init.source, IID_TRANSFORM, Next::Turned(resume))
        }
        Next::Turned(resume) => {
            alone(value)?;
            if sampling_of(resume.init, resume.to) {
                return sample_colors(resume);
            }
            Ok(Step::Ask(Wanted::Inked, Next::Ready(resume)))
        }
        Next::Bitmap(init, first, to) => {
            alone(value)?;
            let plan = Plan { init, to };
            match chosen_dither(first, to, init.asked) {
                Ok(_) if to == Format::Cmyk32 => Ok(Step::Ask(Wanted::Inked, Next::Inking(plan))),
                Ok(_) => ask_format(&mut state.guest, (init.source, state.word), Next::Again(plan)),
                Err(refused) => broken(state, init, code(refused)),
            }
        }
        Next::Again(plan) => {
            if failed(value) {
                return broken(state, plan.init, value);
            }
            let from = format_in(returned)?;
            ask_size(&mut state.guest, (plan.init.source, state.word), Next::Sized(plan, from))
        }
        Next::Sized(plan, from) => {
            if failed(value) {
                return broken(state, plan.init, value);
            }
            let size = size_in(returned)?;
            if !matches!(from, Format::Index(_)) {
                return finished(state, plan.init, size, (from, plan.to), None);
            }
            Ok(Step::Ask(Wanted::Object(Box::new(Object::Palette(Palette::default()))), Next::Source(plan, from, size)))
        }
        Next::Palette { plan, from, size, palette } => {
            let colors = if failed(value) {
                Err(value)
            } else {
                let Some(Object::Palette(colors)) = state.objects.kind_ref(palette) else { return Err(foreign().into()) };
                Ok(colors.clone())
            };
            Ok(Step::Ask(Wanted::Drop(palette), Next::Colored { plan, from, size, colors }))
        }
        Next::Holding { source, left, code } => holding(state, source, left, code),
        Next::Target(..) | Next::Inking(_) | Next::Source(..) | Next::Colored { .. } | Next::Choosing(_) | Next::Colors(_) | Next::Ready(_) => Err(misplaced()),
    }
}

/// 物を離すか最後のエラーを変えた後。
pub(super) fn done_asking(state: &mut State<'_>, next: Next) -> Stepped {
    match next {
        Next::Holding { source, left, code } => holding(state, source, left, code),
        Next::Inking(plan) => ask_format(&mut state.guest, (plan.init.source, state.word), Next::Again(plan)),
        // CMYK の源は、bgra32 にする準備の後でディザと種類を確かめる。
        Next::Ready(resume) => match chosen_dither(resume.first, resume.to, resume.init.asked) {
            Ok(_) => finished(state, resume.init, resume.size, (resume.first, resume.to), None),
            Err(refused) => broken_inked(state, resume.init, code(refused)),
        },
        Next::Colored { plan, from, size, colors } => match colors {
            Err(value) => broken(state, plan.init, value),
            Ok(colors) if colors.colors().is_empty() => broke(state, plan.init, Refusal::PaletteUnavailable.into()),
            Ok(colors) => finished(state, plan.init, size, (from, plan.to), Some(&colors)),
        },
        Next::Transform(_) | Next::First(_) | Next::Size(..) | Next::Target(..) | Next::Bitmap(..) | Next::Again(_) | Next::Sized(..) | Next::Source(..) | Next::Palette { .. } | Next::Clear(..) | Next::Inked(..) | Next::Measured(..) | Next::Turned(_) | Next::Choosing(_) | Next::Colors(_) => Err(misplaced()),
    }
}
