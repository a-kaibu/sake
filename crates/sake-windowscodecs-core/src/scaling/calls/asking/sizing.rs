//! 源の大きさとパレットを聞いて、大きさの変換を作る。

use super::*;

/// 大きさを聞き始めた後の答え。
pub(super) fn measured(mut state: State<'_>, asked: Asked, returned: &Returned) -> Stepped {
    let result = returned.value;
    match asked {
        Asked::Size(known) => {
            if failed(result) {
                // 初めの大きさで断られた物は、索引の形式でなければ、知らない補間を断ったときと同じく形式だけは答える。
                if !matches!(known.format, Format::Index(_))
                    && let Some(stop) = keep_format(&mut state, known.start.this, known.start.mode, known.format)?
                {
                    return given_up(&mut state, known.start, stop);
                }
                return abandoned(&mut state, known.start, result);
            }
            sizing(state, Measured { known, size: size_in(returned)?, palette: 0 })
        }
        Asked::Again(measured) => {
            if failed(result) {
                return abandoned(&mut state, measured.known.start, result);
            }
            if measured.known.start.closest.is_some() {
                return colored(state, measured);
            }
            sized(&mut state, measured.known.start.source, Asked::Resized(measured))
        }
        Asked::Resized(measured) => {
            if failed(result) {
                return abandoned(&mut state, measured.known.start, result);
            }
            colored(state, measured)
        }
        Asked::Palette(measured) => {
            if failed(result) {
                let next = Asked::Refusing { start: measured.known.start, code: result };
                return Ok(Step::Ask(Wanted::DropPalette(measured.palette), Next::Asked(next)));
            }
            queried(state, measured.known.start.source, IID_PLANAR, Asked::Planar(measured))
        }
        Asked::Planar(measured) => {
            alone(result)?;
            ready(&mut state, measured)
        }
        Asked::Transform(_)
        | Asked::First(_)
        | Asked::Converting(_)
        | Asked::Held(_)
        | Asked::Second(_)
        | Asked::Third(_)
        | Asked::Found(_)
        | Asked::Attached(_)
        | Asked::Closest(_)
        | Asked::Fitted(_)
        | Asked::Leaving(_)
        | Asked::Left(_)
        | Asked::Shrunk(_)
        | Asked::Made(_)
        | Asked::Converted(_)
        | Asked::Releasing(_)
        | Asked::Refusing { .. } => Err(foreign()),
    }
}

/// 大きさの後の問い。
pub(super) fn sizing(state: State<'_>, measured: Measured) -> Stepped {
    let mut state = state;
    if native(measured.known.format) {
        return queried(state, measured.known.start.source, IID_PLANAR, Asked::Planar(measured));
    }
    formatted(&mut state, measured.known.start.source, Asked::Again(measured))
}

/// 索引の形式ならパレットを聞き、そうでなければ Q を尋ねる。
fn colored(state: State<'_>, measured: Measured) -> Stepped {
    if !matches!(measured.known.format, Format::Index(_)) {
        return queried(state, measured.known.start.source, IID_PLANAR, Asked::Planar(measured));
    }
    Ok(Step::Ask(Wanted::NewPalette, Next::Asked(Asked::Made(measured))))
}

/// パレットの色を読んで、物を消してから大きさの変換を作る。
fn ready(state: &mut State<'_>, measured: Measured) -> Stepped {
    if measured.palette == 0 {
        return built(state.reborrow(), Built { measured, colors: None });
    }
    let Some(Object::Palette(colors)) = state.objects.kind_ref(measured.palette) else { return Err(foreign()) };
    let built = Built { measured, colors: Some(colors.clone()) };
    Ok(Step::Ask(Wanted::DropPalette(measured.palette), Next::Dropped(built)))
}

/// 聞き終えたもので大きさの変換を作り、源の参照を持つ。
pub(in crate::scaling::calls) fn built(mut state: State<'_>, Built { measured, colors }: Built) -> Stepped {
    let Measured { known: Known { start, format }, size, .. } = measured;
    if colors.as_ref().is_some_and(|colors| colors.colors().is_empty()) {
        return declined(&mut state, start, Refusal::PaletteUnavailable);
    }
    let mode = match interpolation(start.mode) {
        Ok(mode) => mode,
        Err(refusal) => return declined(&mut state, start, refusal),
    };
    let scaler = match Scaler::new(mode, format, colors.as_ref(), size, start.target) {
        Ok(scaler) => scaler,
        Err(why) => return given_up(&mut state, start, scaler_refused(why)),
    };
    if format == Format::Cmyk32 {
        let plan = Asked::Converted(Box::new((start, scaler)));
        return Ok(Step::Ask(Wanted::Inked, Next::Asked(plan)));
    }
    attached(&mut state, start, scaler)
}

/// 作った計算を持つ物にする。
pub(super) fn attached(state: &mut State<'_>, start: Start, scaler: Scaler) -> Stepped {
    let transform = if start.closest.is_some() { start.transform } else { 0 };
    *state.objects.kind_mut(start.this).ok_or_else(foreign)? = Object::GuestScaler(Scaled { source: start.source, scaler: Rc::new(scaler), held: Held::default(), broken: false, transform });
    let rest = if start.transform != 0 { vec![start.transform] } else { Vec::new() };
    series(state, rest, 0)
}
