//! PNG の絵の写し。流れを読む順は [`crate::incoming::pixels`] が決め、行が揃うまで読み足す。

use std::rc::Rc;

use sake_image::Partial;
use sake_num::{Absent, OrAbsent as _};

use super::{Copying, State, Stepped, asked, broken, decoding_of, ended, unsupported, write};
use crate::cases::WindowscodecsCase;
use crate::decoder::idat::Idat;
use crate::grid::lines;
use crate::incoming::Answer;
use crate::incoming::pixels::{Fetched, Fetching, First};

/// `this` の絵のデコーダーの、画素の読み具合。
fn idat_of<'s>(state: &'s mut State<'_>, this: u32) -> Result<&'s mut Idat, crate::answering::Stop> {
    decoding_of(state.objects, this)?.idat.as_mut().ok_or_else(|| broken("画素の読み具合"))
}

/// `this` の絵のデコーダーの見出し。
fn head_of(state: &mut State<'_>, this: u32) -> Result<Rc<[u8]>, crate::answering::Stop> {
    Ok(Rc::clone(&decoding_of(state.objects, this)?.data))
}

/// 読み足した画素の流れ。読み始める前は空。
fn fetched(fetching: Option<&Fetching>) -> &[u8] {
    fetching.map(Fetching::pixels).absent(Absent::Unset, &[])
}

/// 読み足した中身で、写しの下の端までの行が展開できるか。
fn reached(state: &mut State<'_>, copying: &Copying) -> Result<bool, crate::answering::Stop> {
    let head = head_of(state, copying.this)?;
    let idat = idat_of(state, copying.this)?;
    let pixels = fetched(idat.fetching.as_ref());
    let below = lines(copying.rect).end;
    let needed = Partial { head: &head, pixels }.needed(below).map_err(|_| broken("一度読めた PNG の見出し"))?;
    Ok(idat.tally.reach(pixels).is_some_and(|reached| reached >= needed.bytes))
}

/// 求める行が揃っていれば写し、足りなければ読み足す。
pub(super) fn advanced(state: &mut State<'_>, copying: Copying) -> Stepped {
    if reached(state, &copying)? {
        return written(state, &copying, true);
    }
    let idat = idat_of(state, copying.this)?;
    if let Some(fetching) = idat.fetching.as_mut() {
        let ask = fetching.more();
        return asked(&mut state.guest, state.word, copying, ask);
    }
    let (fetching, ask) = Fetching::new(First { at: idat.at, len: idat.len }, idat.size);
    idat.fetching = Some(fetching);
    asked(&mut state.guest, state.word, copying, ask)
}

/// 流れの方法の答え `answer` の後。
pub(super) fn returned(state: &mut State<'_>, copying: Copying, answer: &Answer) -> Stepped {
    let fetching = idat_of(state, copying.this)?.fetching.as_mut().ok_or_else(|| broken("画素を読み足す途中"))?;
    let step = fetching.step(answer);
    // 途中で切れたファイルは、届いた分で行が揃うときだけを測っている。
    if step == Fetched::Cut && reached(state, &copying)? {
        return written(state, &copying, true);
    }
    let idat = idat_of(state, copying.this)?;
    match step {
        Fetched::Ask(ask) => asked(&mut state.guest, state.word, copying, ask),
        Fetched::Grown => advanced(state, copying),
        Fetched::Failed { result, first: true } => {
            idat.restart();
            Ok(ended(result))
        }
        // 後の失敗は、揃った行だけを書いて S_OK。前の写しで読んだ所からの失敗と、組み込んだ絵の失敗は測っていない。
        Fetched::Failed { first: false, .. } if idat.next == 0 => written(state, &copying, false),
        Fetched::Failed { first: false, .. } | Fetched::Cut | Fetched::Ended | Fetched::Unmeasured => Err(unsupported(WindowscodecsCase::UnmeasuredFile)),
    }
}

/// 読んだ中身の絵から、写しの矩形を置き場へ書いて S_OK。`whole` でなければ流れの失敗で止まった写しで、次は初めから読む。
fn written(state: &mut State<'_>, copying: &Copying, whole: bool) -> Stepped {
    let head = head_of(state, copying.this)?;
    let idat = idat_of(state, copying.this)?;
    let pixels = fetched(idat.fetching.as_ref());
    let read = Partial { head: &head, pixels };
    if !whole && read.needed(0).map_err(|_| broken("一度読めた PNG の見出し"))?.woven {
        return Err(unsupported(WindowscodecsCase::UnmeasuredFile));
    }
    let length = pixels.len();
    let picture = match &idat.picture {
        Some((made, picture)) if *made == length => Rc::clone(picture),
        Some(_) | None => {
            let picture = Rc::new(read.picture().map_err(|_| broken("一度読めた PNG の見出し"))?);
            idat.picture = Some((length, Rc::clone(&picture)));
            picture
        }
    };
    if whole {
        idat.next = lines(copying.rect).end;
    } else {
        idat.restart();
    }
    write::placed(state, copying, &picture, copying.rect)?;
    Ok(ended(0))
}
