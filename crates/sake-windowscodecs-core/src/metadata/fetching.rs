//! OnDemand で作ったゲームの流れの GIF の塊を、初めて中身を尋ねたときに流れから読む。
//!
//! 読むもの一つごとに、今の位置を聞き、読む所へ移り、読み、元の位置へ戻る (guest/wicgifdemand.golden)。読み終えた中身はデコーダーが覚えて、
//! 二度目からは流れを呼ばない。読みと移動の失敗は、Windows の答える中身を測っていないので止まる。

use std::rc::Rc;

use sake_save::Save;
use sake_winapi::word::Word;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Ask as Asks, Halt, Step};

use super::creating::streamed;
use crate::answering::{Stop, foreign};
use crate::cases::WindowscodecsCase;
use crate::incoming::asking::{Calling, Received, Waiting, allocated, asked, received};
use crate::incoming::gif::{Extent, IMAGE, Listed};
use crate::incoming::{Answer, Ask};
use crate::object::Object;
use crate::source::Objects;

#[cfg(test)]
mod tests;

/// 読むために殻に頼むこと。
#[derive(Debug)]
pub enum Demand {
    /// 流れの方法を呼ぶ。
    Call(Invoke),
    /// ゲストのヒープから取る。
    Alloc(u32),
    /// 読みの置き場の先頭 `count` バイトを読んで、置き場を返す。
    Take {
        /// 置き場。
        block: u32,
        /// 読む数。
        count: u32,
    },
}

impl From<Invoke> for Demand {
    fn from(invoke: Invoke) -> Self {
        Self::Call(invoke)
    }
}

impl Asks for Demand {
    type Reply = Delivered;
}

/// [`Demand`] の済み方。
#[derive(Debug)]
pub enum Delivered {
    /// 方法の戻り。
    Returned(Returned),
    /// 取ったブロック。取れなければ無い。
    Block(Option<u32>),
    /// 読んだバイト。
    Taken(Vec<u8>),
}

/// 次の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 位置を聞いた。
    Place,
    /// 読む所へ移った。
    Seek,
    /// 読んだ。
    Read,
    /// 元の位置へ戻した。
    Back,
}

/// 読んでいる塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Fetch {
    /// 流れ。
    stream: u32,
    /// デコーダーのポインタ。
    owner: u32,
    /// 塊の番目。
    index: u32,
    /// 塊の区切りの位置。
    at: u64,
    /// 拡張の種類。
    label: u8,
    /// 読むもの。
    parts: Vec<Extent>,
    /// 読んでいる `parts` の番号。
    next: u32,
    /// 読む前の位置。
    saved: u64,
    /// 直前の呼び出し。
    stage: Stage,
    /// 読んだバイト。
    raw: Vec<u8>,
    /// 直前の呼び出しの答えの受け取り方。
    waiting: Waiting,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Fetching {
    /// 方法を呼んだ。
    Called(Box<Fetch>),
    /// 読みの置き場を取った。
    Allocated(Box<Fetch>, u32),
    /// 読みの置き場を読んだ。
    Taken(Box<Fetch>, u32),
}

/// 進み。
pub(crate) enum Progress {
    /// 殻への頼み。
    Ask(Demand, Fetching),
    /// 読み終えて覚えた。
    Done,
    /// 読めずに、呼び出しの答えにする。
    Refused(Stop),
}

impl Calling for Fetch {
    type Wanted = Demand;
    type Next = Fetching;

    fn stream(&self) -> u32 {
        self.stream
    }

    fn expect(&mut self, waiting: Waiting) {
        self.waiting = waiting;
    }

    fn called(self) -> Fetching {
        Fetching::Called(Box::new(self))
    }

    fn reserved(self, len: u32) -> (Demand, Fetching) {
        (Demand::Alloc(len), Fetching::Allocated(Box::new(self), len))
    }
}

/// 読めない塊。
fn refused() -> Halt {
    Halt::Refused(WindowscodecsCase::Metadata.into())
}

/// 呼び出しの頼みを進みにする。
fn progressed(step: Result<Step<Demand, Fetching>, Stop>) -> Result<Progress, Halt> {
    match step {
        Ok(Step::Ask(demand, next)) => Ok(Progress::Ask(demand, next)),
        Ok(Step::Done(_)) => Err(foreign()),
        Err(stop) => Ok(Progress::Refused(stop)),
    }
}

/// デコーダー `owner` の番目 `index` の塊を読み始める。
///
/// # 契約
/// - 拒む: 読んでいない塊でなければ止まる @test(tests::only_pending_blocks_are_fetched)
/// - 後: 今の位置の問い合わせ @test(sake::guests wicgifdemand::the_default_host_matches_windows)
pub(crate) fn start(objects: &Objects, (guest, word): (&mut Guest<'_>, Word), owner: u32, index: u32) -> Result<Progress, Halt> {
    let Some(Object::Decoder(decoding)) = objects.kind_ref(owner) else { return Err(foreign()) };
    let pending = decoding.animation.as_ref().and_then(|animation| animation.part(index));
    let Some(Listed::Pending { label, at, parts }) = pending else { return Err(refused()) };
    let stream = decoding.tap.guest().ok_or_else(refused)?;
    let fetch = Fetch { stream, owner, index, at: *at, label: *label, parts: parts.clone(), next: 0, saved: 0, stage: Stage::Place, raw: Vec::new(), waiting: Waiting::Plain };
    progressed(asked(guest, word, fetch, Ask::Here))
}

/// 頼みが済んだ後。
///
/// # 契約
/// - 拒む: 流れの失敗と足りない読みは `Metadata` で止まる @test(tests::failures_stop)
/// - 後: 次の頼みか、読み終え @test(sake::guests wicgifdemand::the_default_host_matches_windows)
pub(crate) fn resume(objects: &mut Objects, (guest, word): (&mut Guest<'_>, Word), next: Fetching, delivered: Delivered) -> Result<Progress, Halt> {
    match (next, delivered) {
        (Fetching::Called(fetch), Delivered::Returned(returned)) => match received(fetch.waiting, &returned)? {
            Received::Answer(answer) => advanced(objects, (guest, word), *fetch, &answer),
            Received::Take { block, count } => Ok(Progress::Ask(Demand::Take { block, count }, Fetching::Taken(fetch, returned.value))),
        },
        (Fetching::Allocated(fetch, len), Delivered::Block(block)) => progressed(allocated(guest, word, *fetch, len, block)),
        (Fetching::Taken(fetch, result), Delivered::Taken(bytes)) => advanced(objects, (guest, word), *fetch, &Answer { result, value: 0, bytes }),
        _ => Err(foreign()),
    }
}

/// 流れの方法の答えを受けて、次の呼び出しへ進む。
fn advanced(objects: &mut Objects, (guest, word): (&mut Guest<'_>, Word), mut fetch: Fetch, answer: &Answer) -> Result<Progress, Halt> {
    // HRESULT の失敗は最上位のビット。
    if answer.result >= 0x8000_0000 {
        return Err(refused());
    }
    let part = fetch.parts.get(usize::try_from(fetch.next).map_err(|_| foreign())?).copied().ok_or_else(foreign)?;
    let ask = match fetch.stage {
        Stage::Place => {
            fetch.saved = answer.value;
            fetch.stage = Stage::Seek;
            Ask::Back { at: fetch.at.saturating_add(part.at) }
        }
        Stage::Seek => {
            fetch.stage = Stage::Read;
            Ask::Read { len: part.len }
        }
        Stage::Read => {
            if u32::try_from(answer.bytes.len()) != Ok(part.len) {
                return Err(refused());
            }
            fetch.raw.extend_from_slice(&answer.bytes);
            fetch.stage = Stage::Back;
            Ask::Back { at: fetch.saved }
        }
        Stage::Back => {
            fetch.next = fetch.next.saturating_add(1);
            if usize::try_from(fetch.next).is_ok_and(|next| next < fetch.parts.len()) {
                fetch.stage = Stage::Place;
                Ask::Here
            } else {
                stored(objects, fetch)?;
                return Ok(Progress::Done);
            }
        }
    };
    progressed(asked(guest, word, fetch, ask))
}

/// 読んだ塊を覚えて、作ってある塊の並びを組み直す。
///
/// # 契約
/// - 後: 塊は読んだ中身になり、並びはそこから組み直す @test(tests::a_fetched_block_is_remembered) @test(sake::guests wicgifdemand::the_default_host_matches_windows)
fn stored(objects: &mut Objects, fetch: Fetch) -> Result<(), Halt> {
    let Some(Object::Decoder(decoding)) = objects.kind_mut(fetch.owner) else { return Err(foreign()) };
    let block = if fetch.label == IMAGE {
        Listed::Shot(fetch.raw.first_chunk().copied().ok_or_else(refused)?)
    } else {
        Listed::Extension { label: fetch.label, raw: fetch.raw }
    };
    let part = decoding.animation.as_mut().and_then(|animation| animation.part_mut(fetch.index)).ok_or_else(foreign)?;
    *part = block;
    let pictures: Vec<Option<u32>> = decoding.asked.keys().copied().collect();
    for picture in pictures {
        let meta = Rc::new(streamed(decoding, picture).map_err(|_| foreign())?);
        if let Some(asked) = decoding.asked.get_mut(&picture) {
            asked.meta = meta;
        }
    }
    Ok(())
}
