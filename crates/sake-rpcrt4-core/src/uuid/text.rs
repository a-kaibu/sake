//! UUID の文字列の関数。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_ole32_core::guid::{PLAIN_LEN, Width, plain_block, plain_id};
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Begin, Block, NIL, RPC_S_INVALID_STRING_UUID, RPC_S_OK, Release, Uuids, write_answer};
use crate::Rpcrt4Case;

/// 読む文字列の上限 (終わりの 0 を含む)。
const READ_LIMIT: usize = PLAIN_LEN + 1;

/// 読んだ文字列 `text` (`None` は長すぎるか文字にならない) の UUID を `out` へ書く。
fn from_units(guest: &mut Guest<'_>, text: Option<&[u16]>, out: Va) -> Result<Answer, Halt> {
    match text.and_then(plain_id) {
        Some(id) => write_answer(guest, out, &id, RPC_S_OK),
        None => Ok(Answer::new(RPC_S_INVALID_STRING_UUID)),
    }
}

/// `UuidFromStringW(文字列, UUID の出力先)`。NULL は 0 の UUID。初期化しない。
///
/// # Errors
///
/// 触れられない番地。
///
/// # 契約
/// - 後: 16 バイトを書いて RPC_S_OK、UUID の文字列でなければ何も書かず RPC_S_INVALID_STRING_UUID @test(wide_strings_parse_back)
pub fn uuid_from_string_w(mut guest: Guest<'_>, (text, out): (Va, Va)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return write_answer(&mut guest, out, &NIL, RPC_S_OK);
    }
    let units = guest.wide_string(text, READ_LIMIT)?;
    from_units(&mut guest, units.as_deref(), out)
}

/// [`FromStringA`] が借りる状態。
pub struct Narrow<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// rpcrt4 の状態。
    pub uuids: &'a mut Uuids,
    /// 既定のコードページ。
    pub code_page: CodePage,
}

/// `UuidFromStringA(文字列, UUID の出力先)`。NULL は 0 の UUID で初期化しない。
#[derive(Debug)]
pub struct FromStringA;

/// [`FromStringA`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 文字列。
    text: Va,
    /// UUID の出力先。
    out: Va,
}

impl Operation for FromStringA {
    type Args = (Va, Va);
    type State<'a> = Narrow<'a>;
    type Ask = Begin;
    type Next = Reading;

    fn start(mut state: Narrow<'_>, (text, out): (Va, Va)) -> Result<Step<Begin, Reading>, Halt> {
        if text.get() == 0 {
            return write_answer(&mut state.guest, out, &NIL, RPC_S_OK).map(Step::Done);
        }
        Ok(Step::Ask(Begin { first: state.uuids.begin() }, Reading { text, out }))
    }

    fn resume(mut state: Narrow<'_>, next: Reading, (): ()) -> Result<Step<Begin, Reading>, Halt> {
        let bytes = state.guest.c_string(next.text, READ_LIMIT)?;
        let units = bytes.and_then(|bytes| codepage::wide(&bytes, state.code_page));
        from_units(&mut state.guest, units.as_deref(), next.out).map(Step::Done)
    }
}

/// [`ToStringA`] と [`ToStringW`] が借りる状態。
pub struct Printing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// rpcrt4 の状態。
    pub uuids: &'a mut Uuids,
}

/// [`ToStringA`] と [`ToStringW`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Placing {
    /// UUID。
    id: [u8; 16],
    /// 文字列の出力先。
    out: WordOut,
    /// W の文字列か。
    wide: bool,
}

/// 文字列のバイトの並び。
fn block_bytes(id: &[u8; 16], wide: bool) -> Vec<u8> {
    plain_block(id, if wide { Width::Wide } else { Width::Narrow })
}

/// NULL の UUID を拒み、初期化して、文字列のブロックを頼む。
fn print_start(mut state: Printing<'_>, at: Va, out: WordOut, wide: bool) -> Result<Step<Block, Placing>, Halt> {
    if at.get() == 0 {
        return Err(Halt::Refused(Rpcrt4Case::NullUuid.into()));
    }
    let id = state.guest.read::<16>(at)?;
    let first = state.uuids.begin();
    let size = sake_num::len32(block_bytes(&id, wide).len()).ok_or(Halt::Refused(Rpcrt4Case::HeapExhausted.into()))?;
    Ok(Step::Ask(Block { first, size }, Placing { id, out, wide }))
}

/// 取れたブロックに文字列を書き、番地を出力先へ書く。
fn print_resume(mut state: Printing<'_>, next: Placing, block: Option<u32>) -> Result<Step<Block, Placing>, Halt> {
    let block = block.ok_or(Halt::Refused(Rpcrt4Case::HeapExhausted.into()))?;
    state.guest.write(Va::new(block), &block_bytes(&next.id, next.wide))?;
    write_answer(&mut state.guest, next.out.at(), &next.out.encoded(block), RPC_S_OK).map(Step::Done)
}

/// `UuidToStringA` と `UuidToStringW(UUID, 文字列の出力先)`。RpcStringFree で返せる丁度の大きさのブロックに置く。
#[derive(Debug)]
pub struct ToText<const WIDE: bool>;

/// `UuidToStringA`。
pub type ToStringA = ToText<false>;
/// `UuidToStringW`。
pub type ToStringW = ToText<true>;

impl<const WIDE: bool> Operation for ToText<WIDE> {
    type Args = (Va, WordOut);
    type State<'a> = Printing<'a>;
    type Ask = Block;
    type Next = Placing;

    fn start(state: Printing<'_>, (id, out): (Va, WordOut)) -> Result<Step<Block, Placing>, Halt> {
        print_start(state, id, out, WIDE)
    }

    fn resume(state: Printing<'_>, next: Placing, block: Option<u32>) -> Result<Step<Block, Placing>, Halt> {
        print_resume(state, next, block)
    }
}

/// `RpcStringFreeA(文字列の変数)` と `RpcStringFreeW(文字列の変数)`: 変数の NULL でない文字列を放し、変数を NULL にする。
#[derive(Debug)]
pub struct StringFree;

/// [`StringFree`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Freeing {
    /// 文字列の変数。
    slot: WordOut,
}

impl Operation for StringFree {
    type Args = (WordOut,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = Freeing;

    fn start(mut guest: Guest<'_>, (slot,): (WordOut,)) -> Result<Step<Release, Freeing>, Halt> {
        let held = match slot.width() {
            Word::Narrow => u64::from(u32::from_le_bytes(guest.read::<4>(slot.at())?)),
            Word::Wide => u64::from_le_bytes(guest.read::<8>(slot.at())?),
        };
        if held == 0 {
            return write_answer(&mut guest, slot.at(), &slot.encoded(0), RPC_S_OK).map(Step::Done);
        }
        // ヒープのブロックは 4GB より下にあるので、それより上の番地はヒープのブロックでない。
        let block = u32::try_from(held).map_err(|_| Halt::Refused(Rpcrt4Case::TextNotAllocated.into()))?;
        Ok(Step::Ask(Release { block }, Freeing { slot }))
    }

    fn resume(mut guest: Guest<'_>, next: Freeing, freed: bool) -> Result<Step<Release, Freeing>, Halt> {
        if !freed {
            return Err(Halt::Refused(Rpcrt4Case::TextNotAllocated.into()));
        }
        write_answer(&mut guest, next.slot.at(), &next.slot.encoded(0), RPC_S_OK).map(Step::Done)
    }
}
