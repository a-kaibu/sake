//! BSTR の関数 (oleaut32 の `Sys*String*`)。
//!
//! Windows 実機 (guest/bstr.golden・guest/bstrmore.golden) で測った決まり:
//! - BSTR は 8 バイトの境の + 4 の番地で、前の 4 バイトに中身のバイトの数、中身の後に終わりの 0 を持つ ([`sake_winapi::bstr`])。
//! - 元が NULL の SysAllocStringLen は中身を書かない (決まっていない)。SysReAllocStringLen は前の中身の短い方の長さを保つ。
//! - 元は入れ替える BSTR の中を指していてもよい。
//! - 成功は最後のエラーを 0 にする (SysFreeString も。NULL なら変えない)。長さが 0x80000000 以上なら最後のエラーを変えずに
//!   失敗し、ヒープに入らない長さは ERROR_NOT_ENOUGH_MEMORY。失敗した SysReAllocStringLen は前の BSTR を残す。
//! - SysAllocStringByteLen の長さはバイトの数で、奇数でもよい。[`sake_winapi::bstr::byte_room`] が断る長さは最後のエラーを
//!   変えずに失敗する。
//! - SysReAllocString の元が NULL なら、前の BSTR を放して NULL にし、TRUE を返す。

use sake_geom::Span;
use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::DataLength;
use sake_winapi::bstr::{block_of, byte_room, write};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{Room, Unread, room, units};
use crate::cases::Oleaut32Case;

#[cfg(test)]
mod tests;

/// TRUE。
const TRUE: u32 = 1;

/// 元の文字列 `text` の `bytes` バイト。NULL なら `None`。
///
/// # Errors
///
/// 読めない元は扱わない。
pub fn source(guest: &mut Guest<'_>, text: Va, bytes: u32) -> Result<Option<Vec<u8>>, Halt> {
    if text.get() == 0 {
        return Ok(None);
    }
    // 読めない長い元のためにホストのメモリを取らないよう、読めたところまでだけを伸ばす。
    let mut contents = Vec::new();
    let mut left = Unread { at: text.get(), bytes };
    while let Some((piece, rest)) = left.split() {
        let length = usize::try_from(piece.bytes).map_err(|_| Halt::Refused(Oleaut32Case::BstrUnreadable.into()))?;
        contents.extend_from_slice(&refuse_fault(guest.read_vec(Va::new(piece.at), length), Oleaut32Case::BstrUnreadable)?);
        left = rest;
    }
    Ok(Some(contents))
}

/// 0 で終わる元 `text` の UTF-16 のバイト。
fn text_bytes(guest: &mut Guest<'_>, text: Va) -> Result<Vec<u8>, Halt> {
    let units = refuse_fault(guest.wide_string(text, usize::MAX), Oleaut32Case::BstrUnreadable)?;
    let units = units.ok_or(Halt::Refused(Oleaut32Case::BstrUnreadable.into()))?;
    Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
}

/// BSTR `string` のバイトの長さ。NULL は 0。読めなければ access violation。
pub(super) fn length(guest: &mut Guest<'_>, string: Va) -> Result<u32, Halt> {
    match block_of(string.get()) {
        Some(block) => Ok(u32::from_le_bytes(guest.read::<4>(Va::new(block))?)),
        None => Ok(0),
    }
}

/// `SysStringByteLen(BSTR)`。
///
/// # Errors
///
/// 触れられない番地は access violation。
pub fn sys_string_byte_len(mut guest: Guest<'_>, (string,): (Va,)) -> Result<Answer, Halt> {
    Ok(Answer::new(length(&mut guest, string)?))
}

/// `SysStringLen(BSTR)`。UTF-16 の単位の数 (奇数のバイトは切り捨て)。
///
/// # Errors
///
/// 触れられない番地は access violation。
pub fn sys_string_len(mut guest: Guest<'_>, (string,): (Va,)) -> Result<Answer, Halt> {
    Ok(Answer::new(units(length(&mut guest, string)?)))
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 取ったブロックを新しい BSTR にする。
    Fill {
        /// 中身のバイトの数。
        bytes: u32,
        /// 中身 (元が NULL なら書かない)。
        contents: Option<Vec<u8>>,
    },
    /// 取ったブロックを新しい BSTR にして置き場所へ置き、前の BSTR を放す (SysReAllocString)。
    Replace {
        /// 置き場所。
        place: WordOut,
        /// 前の BSTR。
        old: u32,
        /// 中身。
        contents: Vec<u8>,
    },
    /// 取り直したブロックを BSTR にして置き場所へ置く (SysReAllocStringLen)。
    Resized {
        /// 置き場所。
        place: WordOut,
        /// 中身のバイトの数。
        bytes: u32,
        /// 中身。
        contents: Option<Vec<u8>>,
    },
    /// 放した BSTR の後の答え。
    Released(u32),
}

/// 一手。
type Flow = Step<Heap, Next>;

/// 中身が `bytes` バイトの新しい BSTR を頼む。断られる長さは最後のエラーを変えずに NULL。
fn make(bytes: u32, contents: Option<Vec<u8>>) -> Flow {
    match byte_room(bytes) {
        Some(size) => Step::Ask(Heap::Take(size), Next::Fill { bytes, contents }),
        None => Step::Done(Answer::new(0)),
    }
}

/// BSTR `string` を放して `answer` を答える。NULL は何も放さない。
const fn release(string: u32, answer: u32, untouched: Answer) -> Flow {
    match block_of(string) {
        Some(block) => Step::Ask(Heap::Free(block), Next::Released(answer)),
        None => Step::Done(untouched),
    }
}

/// 取ったブロック `block` に BSTR を書く。
fn filled(guest: &mut Guest<'_>, block: u32, bytes: u32, contents: Option<&[u8]>) -> Result<u32, Halt> {
    refuse_fault(write(guest, Span { start: block, len: bytes }, contents), Oleaut32Case::BstrUnreadable)
}

/// 頼みが済んだ後の一手。
///
/// # Errors
///
/// ヒープのブロックでない BSTR の解放と取り直し、取り直せない大きさ、書けない置き場所は扱わない (SysReAllocString の
/// 置き場所は access violation)。
fn proceed(guest: &mut Guest<'_>, next: Next, reply: Heaped) -> Result<Flow, Halt> {
    let refused = |case: Oleaut32Case| Halt::Refused(case.into());
    let done = |value| Answer::fail(WinError::SUCCESS, value);
    match (next, reply) {
        (Next::Fill { bytes, contents }, Heaped::Block(Some(block))) => Ok(Step::Done(done(filled(guest, block, bytes, contents.as_deref())?))),
        (Next::Fill { .. } | Next::Replace { .. }, Heaped::Block(None)) => Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0))),
        (Next::Replace { place, old, contents }, Heaped::Block(Some(block))) => {
            let bytes = u32::try_from(contents.len()).map_err(|_| refused(Oleaut32Case::BstrLengthUnmeasured))?;
            let string = filled(guest, block, bytes, Some(&contents))?;
            guest.write(place.at(), &place.encoded(string))?;
            Ok(release(old, TRUE, done(TRUE)))
        }
        (Next::Resized { place, bytes, contents }, Heaped::Block(Some(block))) => {
            let string = filled(guest, block, bytes, contents.as_deref())?;
            refuse_fault(guest.write(place.at(), &place.encoded(string)), Oleaut32Case::BstrUnreadable)?;
            Ok(Step::Done(done(TRUE)))
        }
        (Next::Resized { .. }, Heaped::Block(None)) => Err(refused(Oleaut32Case::BstrResizeFailed)),
        (Next::Resized { .. }, Heaped::Foreign) | (Next::Released(_), Heaped::Freed(false)) => Err(refused(Oleaut32Case::BstrNotAllocated)),
        (Next::Released(answer), Heaped::Freed(true)) => Ok(Step::Done(done(answer))),
        (Next::Fill { .. } | Next::Replace { .. } | Next::Resized { .. } | Next::Released(_), _) => {
            Err(Halt::Broken(sake_core::end::Broken::State("ヒープの頼みの続きに、別の済み方が届いた")))
        }
    }
}

/// ヒープを頼む BSTR の関数を、引数 `$args` と始め方 `$start` で作る。
macro_rules! bstr_operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Guest<'a>;
            type Ask = Heap;
            type Next = Next;

            fn start(mut guest: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                $start(&mut guest, args)
            }

            fn resume(mut guest: Self::State<'_>, next: Next, reply: Heaped) -> Result<Flow, Halt> {
                proceed(&mut guest, next, reply)
            }
        }
    };
}

fn alloc_string(guest: &mut Guest<'_>, (text,): (Va,)) -> Result<Flow, Halt> {
    if text.get() == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let contents = text_bytes(guest, text)?;
    match u32::try_from(contents.len()) {
        Ok(bytes) => Ok(make(bytes, Some(contents))),
        Err(_) => Ok(Step::Done(Answer::new(0))),
    }
}

fn alloc_string_byte_len(guest: &mut Guest<'_>, (text, bytes): (Va, DataLength)) -> Result<Flow, Halt> {
    let contents = if byte_room(bytes.0).is_some() { source(guest, text, bytes.0)? } else { None };
    Ok(make(bytes.0, contents))
}

/// 長さ `length` の BSTR の中身のバイトの数と、NULL でない元 `text` の中身。断られる長さは `None`。
fn fitting(guest: &mut Guest<'_>, text: Va, length: DataLength) -> Result<Option<(u32, Option<Vec<u8>>)>, Halt> {
    match room(length.0) {
        Room::Fits { bytes } if byte_room(bytes).is_some() => Ok(Some((bytes, source(guest, text, bytes)?))),
        Room::Refused => Ok(None),
        Room::Fits { .. } | Room::TooLong | Room::Unmeasured => Err(Halt::Refused(Oleaut32Case::BstrLengthUnmeasured.into())),
    }
}

fn alloc_string_len(guest: &mut Guest<'_>, (text, length): (Va, DataLength)) -> Result<Flow, Halt> {
    if matches!(room(length.0), Room::TooLong) {
        return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)));
    }
    match fitting(guest, text, length)? {
        Some((bytes, contents)) => Ok(make(bytes, contents)),
        None => Ok(Step::Done(Answer::new(0))),
    }
}

fn re_alloc_string(guest: &mut Guest<'_>, (place, text): (WordOut, Va)) -> Result<Flow, Halt> {
    // ヒープは 4 GB より下なので、番地の幅の置き場所の下の 4 バイトが BSTR の番地。
    let old = u32::from_le_bytes(guest.read::<4>(place.at())?);
    if text.get() == 0 {
        guest.write(place.at(), &place.encoded(0))?;
        return Ok(release(old, TRUE, Answer::new(TRUE)));
    }
    let contents = text_bytes(guest, text)?;
    let Some(size) = u32::try_from(contents.len()).ok().and_then(byte_room) else { return Ok(Step::Done(Answer::new(0))) };
    Ok(Step::Ask(Heap::Take(size), Next::Replace { place, old, contents }))
}

fn re_alloc_string_len(guest: &mut Guest<'_>, (place, text, length): (WordOut, Va, DataLength)) -> Result<Flow, Halt> {
    let Some((bytes, contents)) = fitting(guest, text, length)? else { return Ok(Step::Done(Answer::new(0))) };
    let old = u32::from_le_bytes(refuse_fault(guest.read::<4>(place.at()), Oleaut32Case::BstrUnreadable)?);
    let size = byte_room(bytes).ok_or(Halt::Refused(Oleaut32Case::BstrLengthUnmeasured.into()))?;
    let ask = match block_of(old) {
        Some(block) => Heap::Resize { block, size },
        None => Heap::Take(size),
    };
    Ok(Step::Ask(ask, Next::Resized { place, bytes, contents }))
}

const fn free_string(_: &mut Guest<'_>, (string,): (Va,)) -> Result<Flow, Halt> {
    Ok(release(string.get(), 0, Answer::new(0)))
}

bstr_operation!(
    /// `SysAllocString(元)`。元が NULL なら最後のエラーを変えずに NULL。
    SysAllocString, (Va,), alloc_string
);

bstr_operation!(
    /// `SysAllocStringByteLen(元, バイトの長さ)`。元が NULL なら中身は書かない。
    SysAllocStringByteLen, (Va, DataLength), alloc_string_byte_len
);

bstr_operation!(
    /// `SysAllocStringLen(元, 長さ)`。
    SysAllocStringLen, (Va, DataLength), alloc_string_len
);

bstr_operation!(
    /// `SysReAllocString(BSTR の置き場所, 元)`。元を写してから放す (元は前の BSTR の中を指せる)。
    SysReAllocString, (WordOut, Va), re_alloc_string
);

bstr_operation!(
    /// `SysReAllocStringLen(BSTR の置き場所, 元, 長さ)`。元を読んでから取り直す (元は前の BSTR の中を指せる)。
    SysReAllocStringLen, (WordOut, Va, DataLength), re_alloc_string_len
);

bstr_operation!(
    /// `SysFreeString(BSTR)`。NULL は何もせず、最後のエラーも変えない。
    SysFreeString, (Va,), free_string
);
