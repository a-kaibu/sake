//! 画素の形式と重ねの面の答えの証明。Windows 実機との照合は guest/pixfmt.c・guest/pixopen.c・guest/wglctx.c の縦断試験。

use sake_gl::format::{Buffers, COUNT, Number, Wanted};

use super::super::{INVALID_PIXEL_FORMAT, Opengl32};
use super::super::formats::{Aim, Answer, Target};
use super::Seen;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::user32::Hwnd;

/// 描く先のどれか。
pub(in crate::win::opengl32) fn any_aim() -> Aim {
    let target = match kani::any::<u8>() % 3 {
        0 => Target::Window(Hwnd(kani::any())),
        1 => Target::Memory(Hgdi(kani::any())),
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
    let mut state = Opengl32 { listed: kani::any(), ..Opengl32::default() };
    let first = (!state.listed).then_some(WinError::INVALID_PARAMETER);
    let (answer, bytes) = state.describe(aim, index, size, out);
    let live = matches!(aim, Aim::Live { .. });
    let known = 1 <= index && index <= COUNT;
    assert!(state.listed == (live || first.is_none()));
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
    let mut state = Opengl32 { listed: true, ..Opengl32::default() };
    match state.choose("ChoosePixelFormat", aim, Wanted { flags, pixel_type, color, alpha, accum, depth }) {
        Ok(answer) if aim == Aim::NotDc => assert!(answer == Answer::fail(WinError::INVALID_HANDLE)),
        Ok(answer) => assert!(answer.error.is_none() && 1 <= answer.value && answer.value <= COUNT),
        Err(_) => assert!(aim == Aim::Ended),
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
    let answer = seen.settle("SetPixelFormat", index, None);
    let Seen::Live { target, depth, chosen, .. } = seen else {
        assert!(answer.is_err() == (seen == Seen::Ended));
        assert!(matches!(answer, Ok(held) if held == (Answer::fail(WinError::INVALID_HANDLE), None)) == (seen == Seen::NotDc));
        return;
    };
    let Ok((answer, settled)) = answer else { unreachable!() };
    let kept = chosen.or(settled.map(|(_, number)| number));
    assert!((answer == Answer::quiet(1)) == (known && kept.is_some_and(|number| number.get() == index)));
    assert!((answer == Answer::fail(INVALID_PIXEL_FORMAT)) == (known && chosen.is_some_and(|number| number.get() != index)));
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
    let refused = Answer::fail(WinError::INVALID_HANDLE);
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
    let answer = seen.described(index, plane);
    assert!(answer.value == 0 && answer.error.is_none() == (seen != Seen::NotDc && known && plane == 0));
    let answer = seen.palette(plane);
    assert!(answer.value == 0 && answer.error == (chosen && plane != 0).then_some(WinError::INVALID_PARAMETER));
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
        Seen::Live { target, chosen, .. } => Some(chosen.map(|number| (target, number)).ok_or(INVALID_PIXEL_FORMAT)),
        Seen::NotDc => Some(Err(WinError::INVALID_HANDLE)),
        Seen::Ended => None,
    };
    assert!(seen.start() == expected);
}
