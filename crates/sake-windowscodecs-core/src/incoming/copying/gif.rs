//! GIF の絵の数、絵の選び方、画素の写し。流れを読む順は [`crate::incoming::gif::animation`] が決め、揃った絵の行を写す。

use sake_winapi::portable::WordOut;
use std::rc::Rc;

use sake_image::File;
use sake_winapi::step::Step;

use super::{Copying, Goal, Look, Next, State, Stepped, Wanted, asked, broken, decoding_of, ended, unsupported, write};
use crate::answering::{Stop, given, put};
use crate::cases::WindowscodecsCase;
use crate::decoder::state::Tap;
use crate::grid::lines;
use crate::incoming::Answer;
use crate::incoming::gif::animation::{Animation, Rows, Step as Read, Target};
use crate::refusal::Refusal;
use crate::source::{framed, picture};

/// `this` の絵のデコーダーの、GIF の読み具合。
fn animation_of<'s>(state: &'s mut State<'_>, this: u32) -> Result<&'s mut Animation, Stop> {
    decoding_of(state.objects, this)?.animation.as_mut().ok_or_else(|| broken("GIF の読み具合"))
}

/// `goal` を調べ始める。
pub(super) fn looked(state: &mut State<'_>, Look { this, goal, out }: Look) -> Stepped {
    given(out.at().get())?;
    let decoding = decoding_of(state.objects, this)?;
    let Tap::Guest(stream) = decoding.tap else { return Err(broken("GIF の流れ")) };
    let animation = animation_of(state, this)?;
    let step = match goal {
        Goal::Count => animation.count(),
        Goal::Frame(number) => animation.seek(number),
    };
    pursued(state, Copying { goal: Some((goal, out)), ..Copying::at(this, stream, out.at()) }, step)
}

/// 調べ終えた答えを書く。知った絵はデコーダーのファイルへ足す。
fn found(state: &mut State<'_>, copying: &Copying, (goal, out): (Goal, WordOut)) -> Stepped {
    let animation = animation_of(state, copying.this)?;
    let frames = animation.frames();
    let outline = animation.outline();
    let decoding = decoding_of(state.objects, copying.this)?;
    if decoding.file.pictures.len() != usize::try_from(frames).map_err(|_| broken("絵の数"))? {
        let mut file = File::read(&outline).map_err(|_| unsupported(WindowscodecsCase::UnmeasuredFile))?;
        // 絵の区切りは読み手が流れから調べるので、ファイルの中を読み進めない。
        file.scan = None;
        decoding.file = Rc::new(file);
        decoding.data = Rc::from(outline);
    }
    match goal {
        Goal::Count => {
            put(&mut state.guest, copying.out, &frames.to_le_bytes())?;
            Ok(ended(0))
        }
        Goal::Frame(number) => Ok(Step::Ask(Wanted::Show { decoder: copying.this, number, out }, Next::Shown)),
    }
}

/// 写しを始める。
pub(super) fn started(state: &mut State<'_>, copying: Copying) -> Stepped {
    let (decoding, number) = framed(state.objects, copying.this)?;
    let height = picture(decoding, number).ok_or_else(|| broken("デコーダーの絵"))?.size.height;
    let below = lines(copying.rect);
    let step = animation_of(state, copying.this)?.copy(Target { index: number, height }, Rows { top: below.start, bottom: below.end });
    pursued(state, copying, step)
}

/// 流れの方法の答え `answer` の後。画素を写す間と、絵を調べる間で同じ。
pub(super) fn returned(state: &mut State<'_>, copying: Copying, answer: &Answer) -> Stepped {
    let step = animation_of(state, copying.this)?.answered(answer);
    pursued(state, copying, step)
}

/// 次にすること `step` をする。呼び順を測っていない形と、読めない画素は測っていない。
fn pursued(state: &mut State<'_>, copying: Copying, step: Read) -> Stepped {
    match (step, copying.goal) {
        (Read::Ask(ask), _) => asked(&mut state.guest, state.word, copying, ask),
        (Read::Known, Some(sought)) => found(state, &copying, sought),
        (Read::Missing, Some(_)) => Err(Refusal::FrameMissing.into()),
        (Read::Short, Some(_)) => Err(Refusal::StreamRead.into()),
        (Read::Ready(made), None) => {
            let file = File::read(&made).map_err(|_| unsupported(WindowscodecsCase::UnmeasuredFile))?;
            let picture = file.pictures.first().ok_or_else(|| broken("GIF の絵"))?;
            write::placed(state, &copying, picture, copying.rect)?;
            Ok(ended(0))
        }
        (Read::Blank, None) => {
            let (decoding, number) = framed(state.objects, copying.this)?;
            let format = picture(decoding, number).ok_or_else(|| broken("デコーダーの絵"))?.format;
            write::blank(state, &copying, format, copying.rect)?;
            Ok(ended(0))
        }
        (Read::Known | Read::Missing | Read::Short, None) | (Read::Ready(_) | Read::Blank, Some(_)) => Err(broken("GIF の読み手の答え")),
        (Read::Unmeasured, _) => Err(unsupported(WindowscodecsCase::UnmeasuredFile)),
    }
}
