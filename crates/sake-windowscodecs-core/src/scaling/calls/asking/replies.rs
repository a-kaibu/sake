//! 源の方法が戻った後の進み方。

use super::sizing::{attached, measured, sizing};
use super::*;

/// 源か殻の答えを受けた後。
pub(in crate::scaling::calls) fn answered(mut state: State<'_>, asked: Asked, supplied: Supplied) -> Stepped {
    match asked {
        Asked::Releasing(Releasing { rest, code }) => series(&mut state, rest, code),
        Asked::Made(measured) => {
            let Supplied::Made(palette) = supplied else { return Err(foreign()) };
            let next = Asked::Palette(Measured { palette, ..measured });
            call(&mut state, measured.known.start.source, COPY_PALETTE, [Argument::Value(palette)], next)
        }
        Asked::Converted(plan) => {
            let (start, scaler) = *plan;
            attached(&mut state, start, scaler)
        }
        Asked::Refusing { start, code } => abandoned(&mut state, start, code),
        other @ (Asked::Transform(_)
        | Asked::First(_)
        | Asked::Converting(_)
        | Asked::Held(_)
        | Asked::Second(_)
        | Asked::Third(_)
        | Asked::Size(_)
        | Asked::Again(_)
        | Asked::Resized(_)
        | Asked::Palette(_)
        | Asked::Planar(_)
        | Asked::Found(_)
        | Asked::Attached(_)
        | Asked::Closest(_)
        | Asked::Fitted(_)
        | Asked::Leaving(_)
        | Asked::Left(_)
        | Asked::Shrunk(_)) => {
            let returned = returned(supplied)?;
            replied(state, other, &returned)
        }
    }
}

/// 源の方法が戻った後。
fn replied(mut state: State<'_>, asked: Asked, returned: &Returned) -> Stepped {
    let result = returned.value;
    match asked {
        Asked::Transform(start) => {
            if failed(result) {
                return formatted(&mut state, start.source, Asked::First(start));
            }
            let found = returned.blocks.get(1).and_then(|bytes| bytes.first_chunk()).ok_or_else(foreign)?;
            let start = Start { transform: u32::from_le_bytes(*found), held: true, ..start };
            call(&mut state, start.source, ADD_REF, [], Asked::Found(start))
        }
        Asked::Found(start) => call(&mut state, start.transform, ADD_REF, [], Asked::Attached(start)),
        Asked::Attached(start) => {
            let args = [Argument::Block(start.target.width.to_le_bytes().to_vec()), Argument::Block(start.target.height.to_le_bytes().to_vec())];
            call(&mut state, start.transform, CLOSEST_SIZE, args, Asked::Closest(start))
        }
        Asked::Closest(start) => {
            if failed(result) {
                return call(&mut state, start.source, RELEASE, [], Asked::Leaving(start));
            }
            let start = Start { closest: Some(size_in(returned)?), ..start };
            formatted(&mut state, start.source, Asked::Fitted(start))
        }
        Asked::Leaving(start) => call(&mut state, start.transform, RELEASE, [], Asked::Left(start)),
        Asked::Left(start) => formatted(&mut state, start.source, Asked::First(Start { closest: None, held: false, ..start })),
        Asked::Fitted(start) => {
            if failed(result) {
                return call(&mut state, start.source, RELEASE, [], Asked::Leaving(start));
            }
            if let Some(refusal) = initializable(&state, start)? {
                return declined(&mut state, start, refusal);
            }
            if start.closest == Some(start.target) {
                return queried(state, start.source, IID_PLANAR, Asked::Shrunk(start));
            }
            formatted(&mut state, start.source, Asked::Second(start))
        }
        Asked::Shrunk(start) => {
            alone(result)?;
            let direct = Direct::fitted(Links { source: start.source, transform: start.transform }, start.target);
            *state.objects.kind_mut(start.this).ok_or_else(foreign)? = Object::GuestDirectScaler(direct);
            series(&mut state, vec![start.transform], 0)
        }
        Asked::First(start) => {
            if failed(result) {
                return abandoned(&mut state, start, result);
            }
            queried(state, start.source, IID_CONVERTING, Asked::Converting(start))
        }
        Asked::Converting(start) => {
            alone(result)?;
            call(&mut state, start.source, ADD_REF, [], Asked::Held(Start { held: true, ..start }))
        }
        Asked::Held(start) => {
            if let Some(refusal) = initializable(&state, start)? {
                return declined(&mut state, start, refusal);
            }
            formatted(&mut state, start.source, Asked::Second(start))
        }
        Asked::Second(start) => {
            if failed(result) {
                return abandoned(&mut state, start, result);
            }
            if let Err(refusal) = scaled(format_in(returned)?.bits(), start.target) {
                return declined(&mut state, start, refusal);
            }
            formatted(&mut state, start.source, Asked::Third(start))
        }
        Asked::Third(start) => third(state, start, returned),
        other @ (Asked::Size(_) | Asked::Again(_) | Asked::Resized(_) | Asked::Palette(_) | Asked::Planar(_)) => measured(state, other, returned),
        Asked::Releasing(_) | Asked::Made(_) | Asked::Converted(_) | Asked::Refusing { .. } => Err(foreign()),
    }
}

/// 三度目の形式を聞いた後。
fn third(mut state: State<'_>, start: Start, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return abandoned(&mut state, start, returned.value);
    }
    let format = format_in(returned)?;
    if let Err(refusal) = interpolation(start.mode) {
        if let Some(stop) = keep_format(&mut state, start.this, start.mode, format)? {
            return given_up(&mut state, start, stop);
        }
        return declined(&mut state, start, refusal);
    }
    let known = Known { start, format };
    match start.closest {
        Some(size) => sizing(state, Measured { known, size, palette: 0 }),
        None => sized(&mut state, start.source, Asked::Size(known)),
    }
}
