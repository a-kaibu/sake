//! VARIANT の種類を変える関数 (oleaut32 の `VariantChangeType`・`VariantChangeTypeEx`)。
//!
//! 全て Windows 実機 (guest/varflag.golden・guest/varnumber.golden) で測った。
//! - 元か行き先の種類が VARIANT の種類でなければ DISP_E_BADVARTYPE。参照の元は先を読み、NULL の参照と変えられない組は DISP_E_TYPEMISMATCH。
//! - 配列の参照は、同じ種類になら参照のまま写す。他の参照の種類へは変えられない。
//! - 答えを作り終えてから行き先を空にして書く。失敗した行き先には触れず、元と行き先は同じ番地でもよい。
//! - 文字列を読むか作る変換は、失敗しても最後のエラーを 0 にする。ただし全て ASCII の、`&` で始まる数と、真偽の値にする真偽の値の綴りは、他の変換と同じく変えない。
//! - IUnknown と IDispatch の間は QueryInterface で頼み、断られた答えをそのまま返す。
//! - NULL の文字列は、文字列とバイトの配列には空として、真偽の値には E_INVALIDARG、他の数には DISP_E_TYPEMISMATCH で、最後のエラーは変えない。
//! - バイトの配列と文字列の間は、中身のバイトをそのまま写す。

use sake_num::{Absent, OrAbsent};
use sake_variant::amount::Kind;
use sake_winapi::args::{Flags, LocaleNumber, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::VariantAt;
use sake_winapi::step::Halt;

use crate::bstr::shared;
use crate::cases::Oleaut32Case;
use crate::change::{ARRAY, Asked, BYREF, BYTES, DISPATCH, EMPTY, ERROR, MEASURED, NULL, Plan, TEXT, UNKNOWN, plan, words};
use crate::errand::{Calling, Errand, Op, errand};
use crate::kind::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, held};
use crate::safearray::make::Heap;
use crate::safearray::bytes::Shape;
use crate::safearray::{Fail, bytes, copy};
use crate::variant::{Stored, converted, reached, refused};

#[cfg(test)]
mod tests;

/// 書き終えた答えを行き先へ置く手順を積む。行き先を空にしてから、VARIANT の四語 `words` を書く。
fn deliver(work: &mut Errand, to: u32, words: [u32; 4]) {
    work.next(&[Op::Clear { at: to, quiet: false }, Op::Store { to, words }]);
}

/// QueryInterface の答え `object` を、番地 `to` へ種類 `kind` で置く手順を積む。
pub(crate) fn given(work: &mut Errand, to: u32, kind: u16, object: u32) {
    deliver(work, to, words(kind, u64::from(object)));
}

/// 番地 `from` の VARIANT を、種類 `asked` にして番地 `to` へ書く手順を積む。
fn change(state: &mut Calling<'_>, work: &mut Errand, (to, from): (u32, u32), asked: Asked) -> Result<(), Fail> {
    if asked.flags & !MEASURED != 0 {
        return Err(Fail::Halt(Halt::Refused(Oleaut32Case::ChangeFlags.into())));
    }
    let source = Stored::read(&mut state.memory(), Va::new(from))?;
    if held(source.kind).is_none() || held(asked.kind).is_none() {
        return Err(Fail::Code(DISP_E_BADVARTYPE));
    }
    if source.kind == asked.kind && source.kind & (BYREF | ARRAY) == BYREF | ARRAY {
        deliver(work, to, words(asked.kind, u64::from(source.data[0])));
        return Ok(());
    }
    let wanted = Kind::of(asked.kind).is_some() || matches!(asked.kind, EMPTY | NULL | TEXT | DISPATCH | ERROR | UNKNOWN | BYTES);
    if !wanted {
        return Err(Fail::Code(DISP_E_TYPEMISMATCH));
    }
    let (kind, content) = reached(&mut state.memory(), source, Va::new(from))?;
    let made = match plan(content, kind, asked).map_err(refused)? {
        Plan::Write(made) => made,
        Plan::BytesOfText(string) => {
            let contents = shared::contents(&mut *state.machine, Va::new(string.absent(Absent::Omitted, 0)))?;
            state.machine.keep_error(WinError::SUCCESS)?;
            words(BYTES, u64::from(bytes::make(Heap { machine: &mut *state.machine, word: state.word }, Shape::Bytes, &contents)?))
        }
        Plan::CopyBytes(array) => words(BYTES, u64::from(copy::plain(state, array)?)),
        Plan::TextOfBytes(array) => {
            let contents = bytes::contents(Heap { machine: &mut *state.machine, word: state.word }, Va::new(array))?;
            words(TEXT, u64::from(shared::made(&mut *state.machine, &contents)?))
        }
        Plan::KeepObject(object) => {
            let object = object.absent(Absent::Omitted, 0);
            deliver(work, to, words(asked.kind, u64::from(object)));
            work.next(&[Op::Keep(object)]);
            return Ok(());
        }
        Plan::AskObject(object) => {
            work.next(&[Op::Ask { object, kind: asked.kind, to }]);
            return Ok(());
        }
        Plan::Scalar(step) => converted(&mut state.speaking(), step, kind, asked)?,
    };
    deliver(work, to, made);
    Ok(())
}

/// 旗と種類の語の下の 16 ビット。
const fn short(word: u32) -> u16 {
    let [a, b, ..] = word.to_le_bytes();
    u16::from_le_bytes([a, b])
}

fn changed(state: &mut Calling<'_>, work: &mut Errand, (to, from, flags, kind): (VariantAt, VariantAt, Flags, ValueType)) -> Result<(), Fail> {
    change(state, work, (to.at().get(), from.at().get()), Asked { kind: short(kind.0), flags: short(flags.0), locale: 0 })
}

fn changed_ex(state: &mut Calling<'_>, work: &mut Errand, (to, from, locale, flags, kind): (VariantAt, VariantAt, LocaleNumber, Flags, ValueType)) -> Result<(), Fail> {
    change(state, work, (to.at().get(), from.at().get()), Asked { kind: short(kind.0), flags: short(flags.0), locale: locale.0 })
}

errand!(
    /// `VariantChangeType(行き先, 元, 旗, 種類)`。旗と種類は下の 16 ビットだけを見る。
    VariantChangeType((VariantAt, VariantAt, Flags, ValueType)) => changed
);
errand!(
    /// `VariantChangeTypeEx(行き先, 元, ロケール, 旗, 種類)`。
    VariantChangeTypeEx((VariantAt, VariantAt, LocaleNumber, Flags, ValueType)) => changed_ex
);
