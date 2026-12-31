//! IWICBitmapDecoder::GetFrameCount と GetFrame。流れを読み進めること、GIF の流れを調べること、絵の区画を作ることは殻で、[`Wanted`] で
//! 頼む。
//!
//! 全て Windows 実機 (guest/wicdecoder.golden・guest/wicreach.golden・guest/wicrecount.golden・guest/wicphantom.golden・
//! guest/wicstreamgif.golden) で測った。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::state::Decoding;
use crate::guestly::pointed;
use crate::answering::foreign;
use crate::object::{Face, Object};
use crate::refusal::{Refusal, code};
use crate::source::{Objects, picture};

#[cfg(test)]
mod tests;

/// GIF の流れに調べること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// 絵の数。
    Count,
    /// この番目の絵。
    Frame(u32),
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// GIF の流れのデコーダー `this` を調べて、出力先 `out` に答える。呼び出しの答えは殻が決める。
    Animate {
        /// デコーダー。
        this: u32,
        /// 調べること。
        goal: Goal,
        /// 出力先。
        out: WordOut,
    },
    /// デコーダー `this` の流れを、`upto` 番目の絵の見出しまで読み進める。断れば、その答えで呼び出しを終える。
    Scan {
        /// デコーダー。
        this: u32,
        /// 読む絵の番目 (1 から)。
        upto: u32,
        /// 絵の数を数えるためか。
        counts: bool,
    },
    /// デコーダー `this` の `number` 番目の絵のポインタ (無ければ作る)。
    Shown {
        /// デコーダー。
        this: u32,
        /// 絵の番目。
        number: u32,
    },
}

/// [`Wanted`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 読み進めた。
    Done,
    /// 絵のポインタ。
    Shown(u32),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 流れを調べた。
    Animated,
    /// 絵の数を書く。
    Counted {
        /// 絵の数。
        count: u32,
        /// 出力先。
        out: Va,
    },
    /// 絵まで読み進めた。
    Reached {
        /// デコーダー。
        this: u32,
        /// 絵の番目。
        number: u32,
        /// その番目の絵があるか。
        known: bool,
        /// 出力先。
        out: WordOut,
    },
    /// 絵のポインタができた。
    Shown(WordOut),
}

/// 借りる状態。
pub use crate::object::calls::State;

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 失敗の答えで終える。
const fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(Answer::new(code(refusal))))
}

/// `this` のデコーダー。
fn decoding(objects: &Objects, this: u32) -> Result<&Decoding, Halt> {
    match (objects.face_at(this), objects.kind_ref(this)) {
        (Some(Face::Decoder), Some(Object::Decoder(decoding))) => Ok(decoding),
        _ => Err(foreign()),
    }
}

/// IWICBitmapDecoder::GetFrameCount。
pub struct GetFrameCount;

impl Operation for GetFrameCount {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: デコーダーでない物は `NotWicObject` で止まる
    /// - 後: GIF の流れは調べることを頼む。他は出力先の NULL が E_INVALIDARG で、残りは流れを終わりまで読み進めることを頼む @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicstreamgif::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::frames::tests::the_frames_are_counted_after_the_stream_is_read)
    fn start(state: State<'_>, (this, out): Self::Args) -> Stepped {
        let decoding = decoding(state.objects, this.0)?;
        if decoding.animation.is_some() {
            return Ok(Step::Ask(Wanted::Animate { this: this.0, goal: Goal::Count, out: WordOut::narrow(out) }, Next::Animated));
        }
        let count = u32::try_from(decoding.file.pictures.len()).map_err(|_| Halt::Broken(Broken::State("絵の数")))?;
        if out.get() == 0 {
            return refused(Refusal::InvalidArgument);
        }
        Ok(Step::Ask(Wanted::Scan { this: this.0, upto: u32::MAX, counts: true }, Next::Counted { count, out }))
    }

    /// # 契約
    /// - 拒む: 出力先に書けなければ access violation
    /// - 後: 絵の数を書いて S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::frames::tests::the_frames_are_counted_after_the_stream_is_read)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Counted { count, out }, Supplied::Done) => {
                state.guest.write(out, &count.to_le_bytes())?;
                Ok(Step::Done(Answer::new(0)))
            }
            _ => Err(Halt::Broken(Broken::State("GetFrameCount の頼みと違う答えが届いた"))),
        }
    }
}

/// IWICBitmapDecoder::GetFrame。
pub struct GetFrame;

impl Operation for GetFrame {
    type Args = (ComObject, Index, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: デコーダーでない物は `NotWicObject` で止まる
    /// - 後: GIF の流れは調べることを頼む。他は出力先の NULL が E_INVALIDARG で、残りはその番目まで読み進めることを頼む @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicstreamgif::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::frames::tests::a_frame_is_one_pointer_and_one_more_reference)
    fn start(state: State<'_>, (this, number, out): Self::Args) -> Stepped {
        let decoding = decoding(state.objects, this.0)?;
        let number = number.0;
        if decoding.animation.is_some() {
            return Ok(Step::Ask(Wanted::Animate { this: this.0, goal: Goal::Frame(number), out }, Next::Animated));
        }
        let known = picture(decoding, number).is_some();
        if out.at().get() == 0 {
            return refused(Refusal::InvalidArgument);
        }
        let wanted = Wanted::Scan { this: this.0, upto: number.saturating_add(1), counts: false };
        Ok(Step::Ask(wanted, Next::Reached { this: this.0, number, known, out }))
    }

    /// # 契約
    /// - 拒む: 無い番目は FRAMEMISSING (出力先は触らない)。出力先に書けなければ access violation
    /// - 後: 番目ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake_windowscodecs_core::decoder::frames::tests::a_frame_is_one_pointer_and_one_more_reference)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Reached { known: false, .. }, Supplied::Done) => refused(Refusal::FrameMissing),
            (Next::Reached { this, number, out, .. }, Supplied::Done) => Ok(Step::Ask(Wanted::Shown { this, number }, Next::Shown(out))),
            (Next::Shown(out), Supplied::Shown(address)) => {
                pointed(&mut state.guest, out, address)?;
                state.objects.add_ref(address, foreign())?;
                Ok(Step::Done(Answer::new(0)))
            }
            _ => Err(Halt::Broken(Broken::State("GetFrame の頼みと違う答えが届いた"))),
        }
    }
}
