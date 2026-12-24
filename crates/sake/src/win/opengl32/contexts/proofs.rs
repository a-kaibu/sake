//! 描画の文脈の答えの証明。Windows 実機との照合は guest/wglctx.c の縦断試験。

use sake_gl::format::{COUNT, Number};

use super::super::INVALID_PIXEL_FORMAT;
use super::super::seen::proofs::any_aim;
use super::super::formats::{Aim, Answer, Target};
use super::{BUSY, Link, Usage, copied, deleted, link, shared};
use crate::win::error::WinError;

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
        Aim::NotDc => assert!(answer == Link::Refused(Answer::fail(WinError::INVALID_HANDLE))),
        Aim::Live { .. } | Aim::Ended if busy => assert!(answer == Link::Refused(Answer::fail(BUSY))),
        Aim::Ended => assert!(answer == Link::Refused(Answer::fail(WinError::INVALID_HANDLE))),
        Aim::Live { target, size, .. } => {
            let same = first == second && 1 <= first && first <= COUNT;
            assert!((answer == Link::To(target, size)) == (same && memory == matches!(target, Target::Memory(_))));
            assert!((answer == Link::Refused(Answer::fail(WinError::INVALID_HANDLE))) == format.is_none());
            assert!((answer == Link::Refused(Answer::fail(INVALID_PIXEL_FORMAT))) == (format.is_some() && !same));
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
    assert!((answer == Answer::fail(BUSY)) == (from == Usage::Elsewhere));
    let answer = copied(known.then_some(from), same.then_some(to));
    let free = same && to == Usage::Free;
    assert!(answer.is_err() == (free && known && from == Usage::Elsewhere));
    assert!(matches!(answer, Ok(held) if held == Answer::quiet(1)) == (free && known && from != Usage::Elsewhere));
    let answer = shared(known, same, joined);
    assert!(answer.is_err() == (known && same));
    assert!(matches!(answer, Ok(held) if held == Answer::quiet(1)) == (known && !same && !joined));
}
