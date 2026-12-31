//! 流れの方法一つの呼び方と、答えの受け取り方。読みの置き場は殻が取って返す。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::word::Word;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Ask as Asks, Halt, Step};

use super::{Answer, Ask};
use crate::answering::Stop;
use crate::guestly::queried_of;
use crate::guestly::called;
use crate::refusal::Refusal;

/// IStream の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// ISequentialStream の Read。
const READ: u32 = 3;
/// IStream の Seek。
const SEEK: u32 = 5;
/// IStream の Stat。
const STAT: u32 = 12;
/// STATSTG の大きさ。
const STATSTG: usize = 72;
/// STATFLAG_NONAME。
const NO_NAME: u32 = 1;

/// 呼んだ方法の答えの受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Waiting {
    /// HRESULT だけ。
    Plain,
    /// Seek の書いた位置。
    Here,
    /// Stat の書いた STATSTG。
    Stat,
    /// Read の書いたブロックと読んだ数。
    Read {
        /// ヒープのブロック。
        block: u32,
        /// 頼んだ大きさ。
        len: u32,
    },
}

/// 流れの方法を呼びながら進むもの。
pub(crate) trait Calling: Sized {
    /// 殻への頼み。
    type Wanted: Asks + From<Invoke>;
    /// 頼みが済んだ後の続き。
    type Next;

    /// 流れ。
    fn stream(&self) -> u32;
    /// 呼ぶ方法の答えの受け取り方を覚える。
    fn expect(&mut self, waiting: Waiting);
    /// 方法を呼んだ後の続き。
    fn called(self) -> Self::Next;
    /// 読みの置き場を `len` バイト取る頼み。
    fn reserved(self, len: u32) -> (Self::Wanted, Self::Next);
}

/// 進む先。
type Stepped<C> = Result<Step<<C as Calling>::Wanted, <C as Calling>::Next>, Stop>;

/// 呼んだ方法の戻り。
pub(crate) enum Received {
    /// 呼び順に渡す答え。
    Answer(Answer),
    /// 読みの置き場の先頭 `count` バイトを読んで返す。
    Take {
        /// 置き場。
        block: u32,
        /// 読む数。
        count: u32,
    },
}

/// Seek(`at`, STREAM_SEEK_SET, `out`) の引数。
fn sought(at: u64, out: Argument) -> Vec<Argument> {
    let [a, b, c, d, e, f, g, h] = at.to_le_bytes();
    vec![Argument::Value(u32::from_le_bytes([a, b, c, d])), Argument::Value(u32::from_le_bytes([e, f, g, h])), Argument::Value(0), out]
}

/// 流れの次の方法 `ask` を呼ぶ。読みは置き場を取ってから。
pub(crate) fn asked<C: Calling>(guest: &mut Guest<'_>, word: Word, calling: C, ask: Ask) -> Stepped<C> {
    let (slot, args, waiting) = match ask {
        Ask::Query { iid } => (QUERY_INTERFACE, queried_of(word, iid), Waiting::Plain),
        Ask::AddRef => (ADD_REF, Vec::new(), Waiting::Plain),
        Ask::Release => (RELEASE, Vec::new(), Waiting::Plain),
        Ask::Here => (SEEK, vec![Argument::Value(0), Argument::Value(0), Argument::Value(1), Argument::Block(vec![0; 8])], Waiting::Here),
        Ask::Back { at } => (SEEK, sought(at, Argument::Value(0)), Waiting::Plain),
        Ask::Go { at } => (SEEK, sought(at, Argument::Block(vec![0; 8])), Waiting::Plain),
        Ask::Read { len } => {
            let (wanted, next) = calling.reserved(len);
            return Ok(Step::Ask(wanted, next));
        }
        Ask::Stat => (STAT, vec![Argument::Block(vec![0; STATSTG]), Argument::Value(NO_NAME)], Waiting::Stat),
    };
    invoked(guest, word, calling, (slot, args, waiting))
}

/// 取った置き場 `block` への `len` バイトの Read を呼ぶ。取れていなければ E_OUTOFMEMORY。
pub(crate) fn allocated<C: Calling>(guest: &mut Guest<'_>, word: Word, calling: C, len: u32, block: Option<u32>) -> Stepped<C> {
    let block = block.ok_or(Refusal::OutOfMemory)?;
    let args = vec![Argument::Value(block), Argument::Value(len), Argument::Block(vec![0; 4])];
    invoked(guest, word, calling, (READ, args, Waiting::Read { block, len }))
}

/// 仮想関数 `slot` を呼ぶ。
fn invoked<C: Calling>(guest: &mut Guest<'_>, word: Word, mut calling: C, (slot, args, waiting): (u32, Vec<Argument>, Waiting)) -> Stepped<C> {
    calling.expect(waiting);
    let stream = calling.stream();
    called(guest, (stream, word), slot, args, calling.called())
}

/// 流れの方法の戻りを受け取る。
pub(crate) fn received(waiting: Waiting, returned: &Returned) -> Result<Received, Halt> {
    let broken = || Halt::Broken(Broken::State("流れに渡した場所"));
    let first = || returned.blocks.first().ok_or_else(broken);
    let quad = |bytes: &[u8], at: usize| bytes.get(at..).and_then(<[u8]>::first_chunk).map(|word| u64::from_le_bytes(*word)).ok_or_else(broken);
    let mut answer = Answer { result: returned.value, value: 0, bytes: Vec::new() };
    match waiting {
        Waiting::Plain => {}
        Waiting::Here => answer.value = quad(first()?, 0)?,
        Waiting::Stat => answer.value = quad(first()?, 8)?,
        Waiting::Read { block, len } => {
            let done = first()?.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or_else(broken)?;
            return Ok(Received::Take { block, count: done.min(len) });
        }
    }
    Ok(Received::Answer(answer))
}
