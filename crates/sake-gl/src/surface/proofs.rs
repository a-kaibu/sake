//! 描く先と文脈の答えの証明。Windows 実機との照合は guest/pixfmt.c・guest/pixopen.c・guest/wglctx.c の縦断試験。

use crate::surface::{Described, Sharing};
use super::{Aim, Answer, DcHandle, Link, Refused, Seen, Target, Unmeasured, Usage, WindowHandle, choose, copied, deleted, describe, link, shared};
use crate::format::{Buffers, COUNT, Number, Wanted};

/// 描く先のどれか。
fn any_aim() -> Aim {
    let target = match kani::any::<u8>() % 3 {
        0 => Target::Window(WindowHandle(kani::any())),
        1 => Target::Memory(DcHandle(kani::any())),
        _ => Target::Screen,
    };
    match kani::any::<u8>() % 3 {
        0 => Aim::NotDc,
        1 => Aim::Ended,
        _ => Aim::Live { target, depth: kani::any(), size: kani::any() },
    }
}

/// 形式を選べば番号を、説明を求めれば形式の数を答える。初めの一度だけ ERROR_INVALID_PARAMETER が残る。
#[kani::proof]
#[kani::unwind(42)]
fn gl_format_answers() {
    let aim = any_aim();
    let (index, size, out): (u32, u32, bool) = kani::any();
    let mut listed: bool = kani::any();
    let first = (!listed).then_some(Refused::InvalidParameter);
    let before = listed;
    let (answer, bytes) = describe(&mut listed, &aim, Described { index, size, list: crate::format::List::Generic }, out);
    let live = matches!(aim, Aim::Live { .. });
    let known = 1 <= index && index <= COUNT;
    assert!(listed == (live || before));
    assert!(bytes.is_some() == (live && out && known && size >= 40));
    assert!((answer.value == COUNT) == (live && (!out || known && (size == 0 || size >= 40))));
    assert!(answer.value == COUNT || (answer.value == 0 && answer.error.is_some()));
    assert!(answer.value == 0 || answer.error == first);
}

/// 選ぶ番号はいつも形式の番号。
#[kani::proof]
#[kani::unwind(42)]
fn gl_format_chosen() {
    let aim = any_aim();
    let (flags, pixel_type, color, alpha, accum, depth) = kani::any();
    let mut listed = true;
    match choose(&mut listed, &aim, (Wanted { flags, pixel_type, color, alpha, accum, depth, stencil: kani::any() }, crate::format::List::Generic)) {
        Ok(answer) if aim == Aim::NotDc => assert!(answer == Answer::fail(Refused::InvalidHandle)),
        Ok(answer) => assert!(answer.error.is_none() && 1 <= answer.value && answer.value <= COUNT),
        Err(refused) => assert!(aim == Aim::Ended && refused == Unmeasured::EndedDc),
    }
}

/// 描く先の様子のどれか。
fn any_seen() -> Seen {
    match any_aim() {
        Aim::Live { target, depth, .. } => Seen::Live { target, depth, chosen: Number::new(kani::any()), linked: kani::any() },
        Aim::Ended => Seen::Ended,
        Aim::NotDc => Seen::NotDc,
    }
}

/// 答えが `wanted` か。
fn is(answer: Option<Answer>, wanted: Answer) -> bool {
    answer == Some(wanted)
}

/// 形式は描く先に一度だけ選べる。画面は 32 ビットの色の形式だけ、メモリ DC は深さの合う形式だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_format_kept() {
    let (seen, index): (Seen, u32) = (any_seen(), kani::any());
    let known = 1 <= index && index <= COUNT;
    let answer = seen.settle((index, crate::format::List::Generic), None);
    let Seen::Live { target, depth, chosen, .. } = seen else {
        assert!(answer.is_err() == (seen == Seen::Ended));
        assert!(matches!(answer, Ok(held) if held == (Answer::fail(Refused::InvalidHandle), None)) == (seen == Seen::NotDc));
        return;
    };
    let Ok((answer, settled)) = answer else { unreachable!() };
    let kept = chosen.or(settled.map(|(_, number)| number));
    assert!((answer == Answer::quiet(1)) == (known && kept.is_some_and(|number| number.get() == index)));
    assert!((answer == Answer::fail(Refused::InvalidPixelFormat)) == (known && chosen.is_some_and(|number| number.get() != index)));
    if let Some((held, number)) = settled {
        assert!(chosen.is_none() && held == target && number.get() == index);
        let bits = u32::from(number.format().color.bits());
        assert!(if matches!(target, Target::Memory(_)) { bits == depth } else { bits == 32 });
    }
}

/// 入れ替えは、メモリ DC なら 1、形式を選んでいない窓なら ERROR_INVALID_HANDLE。文脈を結んでいない窓は 0。
#[kani::proof]
#[kani::unwind(1)]
fn gl_format_swaps() {
    let (seen, planes): (Seen, u32) = (any_seen(), kani::any());
    let (live, memory, held, back) = match seen {
        Seen::Live { target, chosen, linked, .. } => (true, matches!(target, Target::Memory(_)), chosen.is_some(), linked && chosen.is_some_and(|number| number.format().buffers == Buffers::Double)),
        Seen::Ended | Seen::NotDc => (false, false, false, false),
    };
    let refused = Answer::fail(Refused::InvalidHandle);
    let layered = held && (planes & 1 == 0 || memory || back);
    let answer = seen.swap();
    assert!(answer.is_none() == (seen == Seen::Ended));
    assert!(is(answer, Answer::quiet(1)) == (memory || back));
    assert!(is(answer, refused) == (seen == Seen::NotDc || live && !memory && !held));
    assert!(seen.turned(planes).is_some() == (planes & 1 != 0 && back && !memory));
    let answer = seen.swap_layers(planes);
    assert!(answer.is_none() == (seen == Seen::Ended));
    assert!(is(answer, Answer::quiet(1)) == layered && !is(answer, refused));
    let answer = seen.swap_one(planes);
    assert!(answer.is_none() == (seen == Seen::Ended));
    assert!(is(answer, Answer::quiet(1)) == (memory || layered) && is(answer, refused) == (seen == Seen::NotDc));
}

/// 重ねの面は無い: 主の面 (0 番) だけが番号として通る。
#[kani::proof]
#[kani::unwind(1)]
fn gl_layer_planes() {
    let seen = any_seen();
    let (index, plane): (u32, i32) = kani::any();
    let known = 1 <= index && index <= COUNT;
    let chosen = matches!(seen, Seen::Live { chosen: Some(_), .. });
    let answer = seen.described((index, crate::format::List::Generic), plane);
    assert!(answer.value == 0 && answer.error.is_none() == (seen != Seen::NotDc && known && plane == 0));
    let answer = seen.palette(plane);
    assert!(answer.value == 0 && answer.error == (chosen && plane != 0).then_some(Refused::InvalidParameter));
    let answer = seen.layer(plane);
    assert!(answer.is_some() == (chosen && plane != 0));
    assert!(answer.is_none_or(|answer| answer.value == 0 && answer.error.is_some() == (plane > 0)));
}

/// 文脈を作れるのは、形式を選んだ生きた描く先だけで、文脈の形式はその形式。
#[kani::proof]
#[kani::unwind(1)]
fn gl_context_starts() {
    let seen = any_seen();
    let expected = match seen {
        Seen::Live { target, chosen, .. } => Some(chosen.map(|number| (target, number)).ok_or(Refused::InvalidPixelFormat)),
        Seen::NotDc => Some(Err(Refused::InvalidHandle)),
        Seen::Ended => None,
    };
    assert!(seen.start() == expected);
}

/// 使われ方のどれか。
fn any_usage() -> Usage {
    match kani::any::<u8>() % 3 {
        0 => Usage::Free,
        1 => Usage::Here,
        _ => Usage::Elsewhere,
    }
}

/// つなぐのは、空いている文脈と、形式も種類も同じ生きた描く先だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_context_links() {
    let (first, second, memory, busy): (u32, u32, bool, bool) = kani::any();
    let aim = any_aim();
    let (format, chosen) = (Number::new(first), Number::new(second));
    let answer = link(aim, format.map(|format| (format, memory)), chosen, busy);
    match aim {
        Aim::NotDc => assert!(answer == Link::Refused(Answer::fail(Refused::InvalidHandle))),
        Aim::Live { .. } | Aim::Ended if busy => assert!(answer == Link::Refused(Answer::fail(Refused::Busy))),
        Aim::Ended => assert!(answer == Link::Refused(Answer::fail(Refused::InvalidHandle))),
        Aim::Live { target, size, .. } => {
            let same = first == second && 1 <= first && first <= COUNT;
            assert!((answer == Link::To(target, size)) == (same && memory == matches!(target, Target::Memory(_))));
            assert!((answer == Link::Refused(Answer::fail(Refused::InvalidHandle))) == format.is_none());
            assert!((answer == Link::Refused(Answer::fail(Refused::InvalidPixelFormat))) == (format.is_some() && !same));
        }
    }
}

/// 消す・写す・使わせる答えが 1 になるのは、使われ方の許すときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_context_ends() {
    let (known, same, joined): (bool, bool, bool) = kani::any();
    let (from, to) = (any_usage(), any_usage());
    let answer = deleted(from, known);
    assert!((answer == Answer::quiet(1)) == (known && from != Usage::Elsewhere));
    assert!((answer == Answer::fail(Refused::Busy)) == (from == Usage::Elsewhere));
    let answer = copied(known.then_some(from), same.then_some(to));
    let free = same && to == Usage::Free;
    assert!(answer.is_err() == (free && known && from == Usage::Elsewhere));
    assert!(matches!(answer, Ok(held) if held == Answer::quiet(1)) == (free && known && from != Usage::Elsewhere));
    let answer = shared(Sharing { known, same, joined });
    assert!(answer.is_err() == (known && same));
    assert!(matches!(answer, Ok(held) if held == Answer::quiet(1)) == (known && !same && !joined));
}
