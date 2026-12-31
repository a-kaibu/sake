//! VARIANT を空にする・写す関数 (oleaut32 の `VariantInit`・`VariantClear`・`VariantCopy`・`VariantCopyInd`)。
//!
//! 全て Windows 実機 (guest/varhold.golden) で測った。
//! - VariantClear は、持っているもの (BSTR・オブジェクト・SAFEARRAY) を放して種類の語だけを 0 にする。参照の先には触れない。
//! - VariantCopy は、元の種類を確かめてから行き先を空にし、写す。数・参照・オブジェクトは 16 バイト全て、BSTR と配列は種類と番地だけを書く。
//!   NULL の BSTR は長さ 0 の BSTR になる。
//! - VariantCopyInd は、参照なら行き先を空にしてから参照の先を写す。書くのは種類と、値の幅だけ。
//! - 種類でなければ DISP_E_BADVARTYPE、参照の先になれない種類は E_INVALIDARG。

use sake_winapi::guest::Va;
use sake_winapi::portable::VariantAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::address::Shifted;
use crate::bstr::shared;
use crate::cases::Oleaut32Case;
use crate::errand::{Calling, Errand, Op, errand};
use crate::safearray::elements::word_at;
use crate::kind::{BYREF, DISP_E_BADVARTYPE, Held, Target, class_id, held, referred, target};
use crate::safearray::{E_INVALIDARG, Fail, copy, destroy};
use crate::variant::{DATA, Reference, Stored, TAIL};

pub mod retype;

#[cfg(test)]
mod tests;

/// VARIANT の大きさ。
const SIZE: u32 = 16;
/// VT_RECORD の参照。
const RECORD_REFERENCE: u16 = BYREF | 0x24;
/// DISP_E_ARRAYISLOCKED。
const DISP_E_ARRAYISLOCKED: u32 = 0x8002_000D;

fn unmeasured(case: Oleaut32Case) -> Fail {
    Fail::Halt(Halt::Refused(case.into()))
}

/// 番地 `start` から `offset` バイト後ろ。
const fn after(start: u32, offset: u32) -> Va {
    Va::new(Shifted { base: start, by: offset }.address())
}

/// 番地 `at` の VARIANT。
fn stored(state: &mut Calling<'_>, at: u32) -> Result<Stored, Halt> {
    Stored::read(&mut state.memory(), Va::new(at))
}

/// 番地 `at` の VARIANT を空にする手順を積む。`quiet` なら、空にできない VARIANT を断らずに残す。種類でなければ DISP_E_BADVARTYPE、
/// 錠のかかった配列なら DISP_E_ARRAYISLOCKED。持っているものを放してから種類を 0 にする。
pub(crate) fn clear(state: &mut Calling<'_>, work: &mut Errand, at: u32, quiet: bool) -> Result<(), Fail> {
    let value = stored(state, at)?;
    if class_id(value.kind) {
        return Err(unmeasured(Oleaut32Case::VariantClassId));
    }
    let [low, info] = value.data;
    let emptied = Op::Kind { at, kind: 0 };
    let Some(held) = held(value.kind) else { return refused(quiet, DISP_E_BADVARTYPE) };
    match held {
        Held::Plain => work.next(&[emptied]),
        Held::Text => work.next(&[Op::FreeText(low), emptied]),
        Held::Object => work.next(&[Op::Release(low), emptied]),
        Held::Array => {
            if destroy::locked(state, low)? {
                return refused(quiet, DISP_E_ARRAYISLOCKED);
            }
            work.next(&[emptied]);
            destroy::destroy(state, work, low, true)?;
        }
        Held::Record => {
            if info != 0 {
                return Err(unmeasured(Oleaut32Case::RecordVariant));
            }
            work.next(&[emptied]);
        }
    }
    Ok(())
}

/// どこにも書かなかった VARIANT の四語の持つもの (文字列とオブジェクトとバイトの配列) を放す手順を積む。
pub(crate) fn release(state: &mut Calling<'_>, work: &mut Errand, [kind, _, low, _]: [u32; 4]) -> Result<(), Fail> {
    let [a, b, ..] = kind.to_le_bytes();
    match held(u16::from_le_bytes([a, b])) {
        Some(Held::Text) => work.next(&[Op::FreeText(low)]),
        Some(Held::Object) => work.next(&[Op::Release(low)]),
        Some(Held::Array) => destroy::destroy(state, work, low, true)?,
        Some(Held::Plain | Held::Record) | None => {}
    }
    Ok(())
}

/// 空にできない VARIANT の扱い。`quiet` なら断らない。
const fn refused(quiet: bool, code: u32) -> Result<(), Fail> {
    if quiet { Ok(()) } else { Err(Fail::Code(code)) }
}

/// 番地 `from` の VARIANT を、番地 `to` の VARIANT へ写す手順を積む。元が種類でなければ行き先に触れない。同じ番地なら何もしない。
pub(crate) fn assign(state: &mut Calling<'_>, work: &mut Errand, to: u32, from: u32) -> Result<(), Fail> {
    if held(stored(state, from)?.kind).is_none() {
        return Err(Fail::Code(DISP_E_BADVARTYPE));
    }
    if to != from {
        work.next(&[Op::Clear { at: to, quiet: false }, Op::Place { to, from }]);
    }
    Ok(())
}

/// 番地 `to` の空の VARIANT へ、種類 `kind` と中身の始めの `bytes` を書く。予約の語と、`bytes` の後ろの中身は元のまま。
fn store(state: &mut Calling<'_>, to: u32, kind: u16, bytes: &[u8]) -> Result<(), Fail> {
    let mut memory = state.memory();
    memory.write(after(to, DATA), bytes)?;
    memory.write(Va::new(to), &kind.to_le_bytes())?;
    Ok(())
}

/// 番地 `to` の VARIANT へ、作った答えの四語を書く。64 ビットの VARIANT の後ろの 8 バイトは 0。
pub(crate) fn deliver(state: &mut Calling<'_>, to: u32, words: [u32; 4]) -> Result<(), Halt> {
    state.memory().write(Va::new(to), &words.map(u32::to_le_bytes).concat())?;
    if state.word == Word::Wide {
        state.memory().write(after(to, TAIL), &[0; 8])?;
    }
    Ok(())
}

/// 番地 `from` の VARIANT の全体を番地 `to` へ写す。32 ビットは 16 バイト (`words`)、64 ビットは後ろの 8 バイトも。
fn whole(state: &mut Calling<'_>, to: u32, from: u32, words: [u32; 4]) -> Result<(), Halt> {
    state.memory().write(Va::new(to), &words.map(u32::to_le_bytes).concat())?;
    if state.word == Word::Wide {
        let mut memory = state.memory();
        let tail = memory.read_vec(after(from, TAIL), 8)?;
        memory.write(after(to, TAIL), &tail)?;
    }
    Ok(())
}

/// 中身の無いレコード (中身と IRecordInfo の番地が 0) を番地 `to` の空の VARIANT へ書く。
fn record(state: &mut Calling<'_>, to: u32, kind: u16) -> Result<(), Fail> {
    let mut bytes = state.word.address(0);
    bytes.extend(state.word.address(0));
    store(state, to, kind, &bytes)
}

/// 番地 `to` の空の VARIANT へ、番地 `from` の VARIANT を写す手順を積む。
pub(crate) fn place(state: &mut Calling<'_>, work: &mut Errand, to: u32, from: u32) -> Result<(), Fail> {
    let value = stored(state, from)?;
    let [low, info] = value.data;
    let held = held(value.kind).ok_or(Fail::Code(DISP_E_BADVARTYPE))?;
    if (held == Held::Record || value.kind == RECORD_REFERENCE) && info != 0 {
        return Err(unmeasured(Oleaut32Case::RecordVariant));
    }
    if value.kind == RECORD_REFERENCE {
        return if low == 0 { record(state, to, value.kind) } else { Err(Fail::Code(E_INVALIDARG)) };
    }
    match held {
        Held::Plain | Held::Object => {
            whole(state, to, from, value.words.0)?;
            if held == Held::Object {
                work.next(&[Op::Keep(low)]);
            }
        }
        Held::Text => {
            let copy = duplicate(state, low)?;
            let bytes = state.word.address(copy);
            store(state, to, value.kind, &bytes)?;
        }
        Held::Array => {
            work.next(&[Op::Kind { at: to, kind: value.kind }]);
            copy::duplicate(state, work, low, after(to, DATA))?;
        }
        Held::Record => record(state, to, value.kind)?,
    }
    Ok(())
}

/// BSTR `string` の写し。NULL は長さ 0 の BSTR になる。
pub(crate) fn duplicate(state: &mut Calling<'_>, string: u32) -> Result<u32, Fail> {
    let contents = shared::contents(&mut *state.machine, Va::new(string))?;
    shared::made(&mut *state.machine, &contents)
}

/// 番地 `to` の空の VARIANT へ、参照 `from` の先を写す手順を積む。`nested` は VARIANT の参照の先か。
pub(crate) fn follow(state: &mut Calling<'_>, work: &mut Errand, to: u32, from: Reference, nested: bool) -> Result<(), Fail> {
    let kind = referred(from.kind);
    let at = Va::new(from.at);
    match target(from.kind).ok_or(Fail::Code(E_INVALIDARG))? {
        Target::Bytes(count) => {
            let bytes = state.memory().read_vec(at, sake_num::host_len(count))?;
            store(state, to, kind, &bytes)
        }
        Target::Decimal => {
            let mut memory = state.memory();
            let bytes = memory.read_vec(at, sake_num::host_len(SIZE))?;
            memory.write(Va::new(to), &bytes)?;
            memory.write(Va::new(to), &kind.to_le_bytes())?;
            Ok(())
        }
        Target::Text => {
            let string = word_at(&mut state.memory(), from.at)?;
            let copy = duplicate(state, string)?;
            let bytes = state.word.address(copy);
            store(state, to, kind, &bytes)
        }
        Target::Object => {
            let object = word_at(&mut state.memory(), from.at)?;
            work.next(&[Op::Keep(object)]);
            let bytes = state.word.address(object);
            store(state, to, kind, &bytes)
        }
        Target::Array => {
            let array = word_at(&mut state.memory(), from.at)?;
            work.next(&[Op::Kind { at: to, kind }]);
            copy::duplicate(state, work, array, after(to, DATA))
        }
        Target::Variant if nested => Err(Fail::Code(E_INVALIDARG)),
        Target::Variant => {
            let inner = stored(state, from.at)?;
            work.next(&[if inner.kind & BYREF == 0 {
                Op::Place { to, from: from.at }
            } else {
                Op::Follow { to, from: inner.reference(), nested: true }
            }]);
            Ok(())
        }
        Target::Record if from.info == 0 => record(state, to, kind),
        Target::Record => Err(unmeasured(Oleaut32Case::RecordVariant)),
    }
}

/// `VariantInit(VARIANT)`。
///
/// # 契約
/// - 後: 全体 (32 ビットは 16 バイト、64 ビットは 24 バイト) を 0 にして S_OK @test(an_initialized_variant_is_zero)
///
/// # Errors
///
/// 触れられない番地。
pub fn variant_init(state: Calling<'_>, (value,): (VariantAt,)) -> Result<Answer, Halt> {
    let mut state = state;
    match value.width() {
        Word::Narrow => state.memory().write(value.at(), &[0; 16])?,
        Word::Wide => state.memory().write(value.at(), &[0; 24])?,
    }
    Ok(Answer::new(0))
}

fn cleared(state: &mut Calling<'_>, work: &mut Errand, (value,): (VariantAt,)) -> Result<(), Fail> {
    clear(state, work, value.at().get(), false)
}

fn assigned(state: &mut Calling<'_>, work: &mut Errand, (to, from): (VariantAt, VariantAt)) -> Result<(), Fail> {
    assign(state, work, to.at().get(), from.at().get())
}

/// 参照でなければ [`assign`]、参照なら行き先を空にしてから [`follow`]。
fn followed(state: &mut Calling<'_>, work: &mut Errand, (to, from): (VariantAt, VariantAt)) -> Result<(), Fail> {
    let (to, from) = (to.at(), from.at());
    let value = stored(state, from.get())?;
    if value.kind & BYREF == 0 {
        return assign(state, work, to.get(), from.get());
    }
    work.next(&[Op::Clear { at: to.get(), quiet: false }, Op::Follow { to: to.get(), from: value.reference(), nested: false }]);
    Ok(())
}

errand!(
    /// `VariantClear(VARIANT)`。
    VariantClear((VariantAt,)) => cleared
);
errand!(
    /// `VariantCopy(行き先, 元)`。
    VariantCopy((VariantAt, VariantAt)) => assigned
);
errand!(
    /// `VariantCopyInd(行き先, 元)`。
    VariantCopyInd((VariantAt, VariantAt)) => followed
);
