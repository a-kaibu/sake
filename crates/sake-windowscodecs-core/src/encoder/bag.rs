//! 絵の設定の IPropertyBag2 の方法。名前の文字列と VARIANT はゲストから読み、名前のブロックは殻に頼む。
//!
//! 全て Windows 実機 (guest/wicencbag.golden) で測った。PROPBAG2 は 32 バイト (x64 は 40)、VARIANT は 16 バイト (x64 は 24)。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::source::Objects;

use super::asking::{copied, Next, Notice, State, Stepped, Supplied, Wanted, finished, mismatched};
use super::options::{Array, Bag, Holds, Property, Written};

mod layout;
mod read;
#[cfg(test)]
mod tests;

use layout::Layout;
pub use read::{Read, Reading};

/// 名前として読む文字の上限。性質の名前より長い名前は、どれにも当たらない。
const NAME: usize = 64;

fn bag(objects: &mut Objects, this: u32) -> Result<&mut Bag, Halt> {
    match objects.kind_mut(this) {
        Some(Object::Options(bag)) => Ok(bag),
        _ => Err(foreign()),
    }
}

const fn refused(refusal: Refusal) -> Result<Answer, Halt> {
    settled(Err(Stop::Refused(refusal)))
}

/// PROPBAG2 の並びの `number` 番目の名前。上限より長い名前は `None`。
fn name(guest: &mut Guest<'_>, options: Va, layout: Layout, number: u32) -> Result<Option<Vec<u16>>, Halt> {
    let at = options.wrapping_add(layout.propbag.wrapping_mul(number));
    let [pointer] = guest.words::<1>(at.wrapping_add(layout.name))?;
    guest.wide_string(Va::new(pointer), NAME)
}

/// IPropertyBag2::CountProperties。
///
/// # 契約
/// - 拒む: 設定の入れ物でない物は `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG、ほかは性質の数 @test(sake::guests wicencbag::the_default_host_matches_windows)
pub fn count_properties(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let count = bag(state.objects, this.0)?.properties().len();
    if out.get() == 0 {
        return refused(Refusal::InvalidArgument);
    }
    state.guest.write_words(out, &[sake_num::len32(count).ok_or_else(mismatched)?])?;
    settled(Ok(()))
}

/// 知らせるのを待つ Write。
#[derive(Clone, Copy, Debug, sake_save::Save)]
pub struct Writing {
    this: u32,
    count: u32,
    options: Va,
    values: Va,
}

/// 読める配列のバイト数の上限。表の性質が受けるどの長さよりずっと大きい。
const ARRAY: u32 = 0x1_0000;

/// IPropertyBag2::Write。
pub struct Write;

impl Operation for Write {
    type Args = (ComObject, DataLength, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 設定の入れ物でない物は `NotWicObject` で止まる
    /// - 後: 0 個と NULL は E_INVALIDARG。ほかは書くことを知らせる @test(sake::guests wicencbag::the_default_host_matches_windows)
    fn start(state: State<'_>, (this, count, options, values): Self::Args) -> Stepped {
        bag(state.objects, this.0)?;
        if count.0 == 0 || options.get() == 0 || values.get() == 0 {
            return refused(Refusal::InvalidArgument).map(Step::Done);
        }
        let writing = Writing { this: this.0, count: count.0, options, values };
        Ok(Step::Ask(Wanted::Notice(Notice::Option), Next::Writing(writing)))
    }

    /// # 契約
    /// - 拒む: 読めなければ access violation。一次元でない配列と、要素の大きさの違う配列は `UnmeasuredOption` で止まる
    /// - 後: 順に [`Bag::write`] し、断ったところで終える @test(sake::guests wicencpopt::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::bag::tests::written_values_are_read_back_from_memory)
    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Writing(writing), Supplied::Done) = (next, supplied) else { return Err(mismatched()) };
        stored(state, writing).map(Step::Done)
    }
}

/// `at` の番地の SAFEARRAY の写し。NULL は `None`。
fn array(guest: &mut Guest<'_>, layout: Layout, at: u32, element: u32) -> Result<Option<Array>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    let found = layout.description(guest, Va::new(at))?;
    let size = found.count.checked_mul(element).filter(|&size| size <= ARRAY);
    let (1, true, Some(size)) = (found.dims, found.element == element, size) else {
        return Err(Halt::Refused(WindowscodecsCase::UnmeasuredOption.into()));
    };
    Ok(Some(Array { lower: found.lower, bytes: guest.read_vec(Va::new(found.data), sake_num::host_len(size))? }))
}

/// `writing` の値を順に書く。
fn stored(mut state: State<'_>, writing: Writing) -> Result<Answer, Halt> {
    let layout = Layout::of(state.word);
    let mut arrays = false;
    for number in 0..writing.count {
        let Some(named) = name(&mut state.guest, writing.options, layout, number)? else { return copied(refused(Refusal::Failed), arrays) };
        let at = writing.values.wrapping_add(layout.variant.wrapping_mul(number));
        let [head, _, value, _] = state.guest.words::<4>(at)?;
        let [low, high, ..] = head.to_le_bytes();
        let holds: Holds = match bag(state.objects, writing.this)?.expects(&named, u16::from_le_bytes([low, high])) {
            Ok(holds) => holds,
            Err(refusal) => return copied(refused(refusal), arrays),
        };
        let written = match holds.element() {
            Some(element) => {
                arrays = true;
                Written::Array(array(&mut state.guest, layout, value, element)?)
            }
            None => Written::Value(value),
        };
        if let Err(refusal) = bag(state.objects, writing.this)?.write(&named, written) {
            return copied(refused(refusal), arrays);
        }
    }
    copied(settled(Ok(())), arrays)
}

/// 名前のブロックを待つ GetPropertyInfo。
#[derive(Clone, Copy, Debug, sake_save::Save)]
pub struct Filling {
    this: u32,
    first: u32,
    left: u32,
    number: u32,
    out: Va,
    got: Va,
}

/// `filling` の次の性質の名前のブロックを頼むか、数を書いて終える。
fn asked(state: &mut State<'_>, filling: Filling) -> Stepped {
    if filling.number == filling.left {
        state.guest.write_words(filling.got, &[filling.left])?;
        return Ok(finished());
    }
    let property = property(state, filling)?;
    let units = property.name.encode_utf16().count().saturating_add(1);
    let size = sake_num::len32(units.saturating_mul(2)).ok_or_else(mismatched)?;
    Ok(Step::Ask(Wanted::Block(size), Next::Filling(filling)))
}

fn property(state: &mut State<'_>, filling: Filling) -> Result<&'static Property, Halt> {
    let at = sake_num::host_len(filling.first.wrapping_add(filling.number));
    bag(state.objects, filling.this)?.properties().get(at).ok_or_else(mismatched)
}

/// IPropertyBag2::GetPropertyInfo。
pub struct GetPropertyInfo;

impl Operation for GetPropertyInfo {
    type Args = (ComObject, DataLength, DataLength, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 設定の入れ物でない物は `NotWicObject` で止まる
    /// - 後: 出力先の NULL は E_INVALIDARG、性質の数を超える範囲は VALUEOUTOFRANGE。ほかは一つずつ名前のブロックを頼む @test(sake::guests wicencbag::the_default_host_matches_windows)
    fn start(mut state: State<'_>, (this, first, count, out, got): Self::Args) -> Stepped {
        let total = sake_num::len32(bag(state.objects, this.0)?.properties().len()).ok_or_else(mismatched)?;
        if out.get() == 0 || got.get() == 0 {
            return refused(Refusal::InvalidArgument).map(Step::Done);
        }
        if first.0.checked_add(count.0).is_none_or(|end| end > total) {
            return refused(Refusal::ValueOutOfRange).map(Step::Done);
        }
        asked(&mut state, Filling { this: this.0, first: first.0, left: count.0, number: 0, out, got })
    }

    /// # 契約
    /// - 拒む: ブロックが取れなければ E_OUTOFMEMORY。書けなければ access violation
    /// - 後: 名前と PROPBAG2 を書いて次の性質へ @test(sake::guests wicencbag::the_default_host_matches_windows)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Filling(mut filling), Supplied::Block(block)) = (next, supplied) else { return Err(mismatched()) };
        let Some(block) = block else { return refused(Refusal::OutOfMemory).map(Step::Done) };
        let property = property(&mut state, filling)?;
        let text: Vec<u8> = property.name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        state.guest.write(Va::new(block), &text)?;
        let layout = Layout::of(state.word);
        let at = filling.out.wrapping_add(layout.propbag.wrapping_mul(filling.number));
        state.guest.write(at, &layout.info(property, block))?;
        filling.number = filling.number.wrapping_add(1);
        asked(&mut state, filling)
    }
}
