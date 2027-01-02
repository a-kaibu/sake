//! IPropertyBag2::Read。配列の性質は、新しい SAFEARRAY を殻に頼みながら一つずつ返す。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use crate::answering::settled;
use crate::refusal::Refusal;

use super::super::asking::{Next, Notice, State, Stepped, Supplied, Wanted, copied, mismatched};
use super::super::options::{Holds, Written};
use super::layout::{Layout, variant};
use super::{bag, name, refused};

/// 読むことを知らせるのを待つ Read。
#[derive(Clone, Copy, Debug, sake_save::Save)]
pub struct Reading {
    this: u32,
    count: u32,
    options: Va,
    values: Va,
    errors: Va,
    number: u32,
    /// 配列を一つでも返したか。
    arrays: bool,
}

/// IPropertyBag2::Read。
pub struct Read;

impl Operation for Read {
    type Args = (ComObject, DataLength, Va, Va, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 設定の入れ物でない物は `NotWicObject` で止まる
    /// - 後: 0 個と NULL (エラーの記録を除く) は E_INVALIDARG。ほかは読むことを知らせる @test(sake::guests wicencbag::the_default_host_matches_windows)
    fn start(state: State<'_>, (this, count, options, _log, values, errors): Self::Args) -> Stepped {
        bag(state.objects, this.0)?;
        if count.0 == 0 || options.get() == 0 || values.get() == 0 || errors.get() == 0 {
            return refused(Refusal::InvalidArgument).map(Step::Done);
        }
        let reading = Reading { this: this.0, count: count.0, options, values, errors, number: 0, arrays: false };
        Ok(Step::Ask(Wanted::Notice(Notice::Option), Next::Reading(reading)))
    }

    /// # 契約
    /// - 拒む: 読み書きできなければ access violation。配列が作れなければ E_OUTOFMEMORY
    /// - 後: 知らない名前は E_FAIL で、その性質から後は何も書かない。ほかは VARIANT と HRESULT の 0 を書く。書いた配列は新しい
    ///   SAFEARRAY を作って返す @test(sake::guests wicencbag::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::bag::tests::written_values_are_read_back_from_memory)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let Next::Reading(mut reading) = next else { return Err(mismatched()) };
        match supplied {
            Supplied::Done => {}
            Supplied::Array(Some(made)) => {
                let kind = match asked_property(&mut state, reading)? {
                    Ok((kind, _)) => kind,
                    Err(refusal) => return copied(refused(refusal), reading.arrays).map(Step::Done),
                };
                reported(&mut state, reading, kind, made)?;
                reading.number = reading.number.wrapping_add(1);
                reading.arrays = true;
            }
            Supplied::Array(None) => return refused(Refusal::OutOfMemory).map(Step::Done),
            Supplied::Lost | Supplied::Made(_) | Supplied::Framed { .. } | Supplied::Attached(_) | Supplied::Row(_) | Supplied::Block(_) => return Err(mismatched()),
        }
        answered(state, reading)
    }
}

/// `reading` の今の性質の名前と、VARIANT の種類と中身。
fn asked_property(state: &mut State<'_>, reading: Reading) -> Result<Result<(u16, Written), Refusal>, Halt> {
    let layout = Layout::of(state.word);
    let Some(named) = name(&mut state.guest, reading.options, layout, reading.number)? else { return Ok(Err(Refusal::Failed)) };
    Ok(bag(state.objects, reading.this)?.read(&named))
}

/// 今の性質の VARIANT と HRESULT の 0 を書く。
fn reported(state: &mut State<'_>, reading: Reading, kind: u16, value: u32) -> Result<(), Halt> {
    let layout = Layout::of(state.word);
    state.guest.write(reading.values.wrapping_add(layout.variant.wrapping_mul(reading.number)), &variant(layout, kind, value))?;
    state.guest.write_words(reading.errors.wrapping_add(reading.number.wrapping_mul(4)), &[0])?;
    Ok(())
}

/// `reading` の性質の値を順に書き、配列はその作成を頼む。
fn answered(mut state: State<'_>, mut reading: Reading) -> Stepped {
    while reading.number < reading.count {
        let (kind, written) = match asked_property(&mut state, reading)? {
            Ok(found) => found,
            Err(refusal) => return copied(refused(refusal), reading.arrays).map(Step::Done),
        };
        let value = match written {
            Written::Value(value) => value,
            Written::Array(None) => 0,
            Written::Array(Some(array)) => {
                let element = if kind == Holds::Words.kind() { 4 } else { 1 };
                let wanted = Wanted::Array { element, lower: array.lower, bytes: array.bytes };
                return Ok(Step::Ask(wanted, Next::Reading(reading)));
            }
        };
        reported(&mut state, reading, kind, value)?;
        reading.number = reading.number.wrapping_add(1);
    }
    copied(settled(Ok(())), reading.arrays).map(Step::Done)
}

