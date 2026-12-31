//! JPEG の絵の写し。流れを読む順は [`crate::incoming::scan`] が決め、行が解読できるまで読んで、解読できた行を写す。絵は読んだ中身
//! から作り直すので保存しない。

use std::rc::Rc;

use sake_image::{Picture, Rect, Shrink, Size};

use super::{Copying, State, Stepped, asked, broken, decoding_of, ended, pulled, unsupported, write};
use crate::answering::Stop;
use crate::cases::WindowscodecsCase;
use crate::incoming::Answer;
use crate::incoming::scan::{Band, Pulled, Stream};

/// `this` の絵のデコーダーの、JPEG の読み具合。
pub(super) fn stream_of<'s>(state: &'s mut State<'_>, this: u32) -> Result<&'s mut Stream, Stop> {
    decoding_of(state.objects, this)?.scan.as_mut().ok_or_else(|| unsupported(WindowscodecsCase::ForeignStream))
}

/// `this` の絵の写しに要る所まで読み始める。
pub(super) fn started(state: &mut State<'_>, copying: Copying) -> Stepped {
    let band = Band::of(copying.rect);
    let stream = stream_of(state, copying.this)?;
    stream.scaled(Shrink::Whole);
    let pulled = stream.begin(band);
    pursued(state, copying, pulled)
}

/// 流れの方法の答え `answer` を受けて、続きを読むか、行を書く。
pub(super) fn returned(state: &mut State<'_>, copying: Copying, answer: &Answer) -> Stepped {
    let pulled = stream_of(state, copying.this)?.step(answer);
    pursued(state, copying, pulled)
}

/// 次にすること `pulled` をする。失敗なら解読できた行までを書く。
fn pursued(state: &mut State<'_>, copying: Copying, pulled: Pulled) -> Stepped {
    if copying.pull.is_some() {
        return pulled::pursued(state, copying, pulled);
    }
    let below = Band::of(copying.rect).bottom;
    let (result, end) = match pulled {
        Pulled::Ask(ask) => return asked(&mut state.guest, state.word, copying, ask),
        Pulled::Ready => (0, below),
        Pulled::Failed { result, ready } => (result, ready.min(below)),
        Pulled::Unmeasured => return Err(unsupported(WindowscodecsCase::UnmeasuredFile)),
    };
    written(state, &copying, end)?;
    Ok(ended(result))
}

/// 写しの上の端から `end` の手前の行までを置き場へ書く。
fn written(state: &mut State<'_>, copying: &Copying, end: u32) -> Result<(), Stop> {
    let top = copying.rect.y;
    let count = Band { top, bottom: end }.height();
    if count == 0 {
        return Ok(());
    }
    let picture = decoded(stream_of(state, copying.this)?, Shrink::Whole)?;
    if picture.size.height < end {
        return Err(broken("JPEG の行の数"));
    }
    let rect = Rect { x: copying.rect.x, y: top, size: Size { width: copying.rect.size.width, height: count } };
    write::placed(state, copying, &picture, rect)
}

/// 読んだ中身を割合 `shrink` で解読した絵。中身が増えるまで同じ絵を使う (割合を変えれば [`Stream::scaled`] が捨てる)。
pub(super) fn decoded(stream: &mut Stream, shrink: Shrink) -> Result<Rc<Picture>, Stop> {
    let length = stream.decodable().len();
    if let Some((made, picture)) = &stream.picture
        && *made == length
    {
        return Ok(Rc::clone(picture));
    }
    let picture = Rc::new(sake_image::shrunk(stream.decodable(), shrink).map_err(|_| unsupported(WindowscodecsCase::UnmeasuredFile))?);
    stream.picture = Some((length, Rc::clone(&picture)));
    Ok(picture)
}
