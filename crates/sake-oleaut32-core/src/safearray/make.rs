//! SAFEARRAY を作る関数。
//!
//! - SafeArrayCreate と SafeArrayCreateEx は、記述を作ってからデータを取る。データが取れなければ記述を放して NULL (最後のエラーは 0)。
//!   要素にならない型・NULL の範囲・0 個か 0xFFFF を超える次元は、何も確保せず NULL。
//! - SafeArrayCreateVector の、記述とデータの大きさの和は 0x7FFFFFFF まで。超えれば何も確保せず NULL。
//! - SafeArrayAllocDescriptorEx はどの型も断らず、型か IID を置く。要素の大きさは 0 のまま。
//! - SafeArrayAllocData は錠も前のデータも見ず、新しいデータに替える。
//! - 確保か解放をした呼び出しは、成功すれば最後のエラーを 0 にする。

use sake_winapi::alloc::Blocks;
use sake_winapi::args::{DataLength, Number, Offset, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Array, E_INVALIDARG, Fail, S_OK, after, bounds_at, settled};
use crate::cases::Oleaut32Case;
use crate::descriptor::{Front, HIDDEN, VECTOR_DATA, block_len, vector_room};
use crate::layout::{self, Bound, CREATE_VECTOR, VT_RECORD, size};

#[cfg(test)]
mod tests;

/// E_OUTOFMEMORY。
pub const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_POINTER。
pub const E_POINTER: u32 = 0x8000_4003;

/// 呼んだプロセスのメモリ。
pub(super) fn guest<M: Blocks>(machine: &mut M) -> Guest<'_> {
    let process = machine.process();
    Guest::new(machine, process)
}

/// 型の引数 `vartype` の、使われる下位の 16 ビット。
const fn kind(vartype: u32) -> u16 {
    let [low, high, ..] = vartype.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 0 で埋めた `size` バイトのブロック。
///
/// # 契約
/// - 拒む: 取れなければ `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY
/// - 後: ブロックの先頭で、最後のエラーは 0 @test(a_block_is_taken_and_released)
///
/// # Errors
///
/// ヒープの覚えの失敗。
pub fn block<M: Blocks>(machine: &mut M, size: u32) -> Result<Option<u32>, Halt> {
    let start = machine.take(size, true)?;
    machine.keep_error(if start.is_some() { WinError::SUCCESS } else { WinError::NOT_ENOUGH_MEMORY })?;
    Ok(start)
}

/// ブロック `start` を放す。
///
/// # 契約
/// - 拒む: ヒープのブロックでなければ `Refused`
/// - 後: 放して、最後のエラーは 0 @test(a_block_is_taken_and_released)
///
/// # Errors
///
/// 上の拒むもの。
pub fn release<M: Blocks>(machine: &mut M, start: u32) -> Result<(), Halt> {
    if !machine.give(start)? {
        return Err(Halt::Refused(Oleaut32Case::ArrayNotAllocated.into()));
    }
    machine.keep_error(WinError::SUCCESS)
}

/// `front` の欄の記述。後ろに `room` バイトのデータを続ける。取れなければ `None`。
fn descriptor<M: Blocks>(machine: &mut M, front: Front, room: u32) -> Result<Option<u32>, Halt> {
    let Some(start) = block(machine, block_len(front.dims, room))? else {
        return Ok(None);
    };
    guest(machine).write(Va::new(start), &front.bytes())?;
    Ok(Some(after(start, HIDDEN).get()))
}

/// 次元の数 `dims` の、型 `vartype` の空の記述を `out` へ書く。
fn describe<M: Blocks>(machine: &mut M, vartype: Option<u16>, dims: u32, out: Va) -> Result<u32, Fail> {
    let dims = u16::try_from(dims).ok().filter(|dims| *dims != 0).ok_or(Fail::Code(E_INVALIDARG))?;
    if out.get() == 0 {
        return Err(Fail::Code(E_POINTER));
    }
    let made = descriptor(machine, Front { dims, vartype, element: 0, features: 0 }, 0)?.ok_or(Fail::Code(E_OUTOFMEMORY))?;
    guest(machine).write(out, &made.to_le_bytes())?;
    Ok(S_OK)
}

/// 範囲 `bounds` の配列 `array` に、0 で埋めた新しいデータを持たせる。大きさが 32 ビットを超えるか取れなければ偽。
fn fill<M: Blocks>(machine: &mut M, array: Array, bounds: &[Bound]) -> Result<bool, Halt> {
    let Some(bytes) = size(array.element, bounds) else { return Ok(false) };
    let Some(data) = block(machine, bytes)? else { return Ok(false) };
    array.set_data(&mut guest(machine), data)?;
    Ok(true)
}

/// 型 `vartype` で範囲 `bounds` (右の次元から) の、データを記述と別に取る配列。
///
/// # 契約
/// - 拒む: 要素にならない型か、記述を取れなければ 0 の答え
/// - 後: 全ての要素が 0 の配列の番地。データを取れなければ記述を放して 0 @test(an_array_holds_zeros_of_its_size)
///
/// # Errors
///
/// 上の拒むものと、ヒープの覚えの失敗。
pub fn apart<M: Blocks>(machine: &mut M, vartype: u16, bounds: &[Bound]) -> Result<u32, Fail> {
    let (element, features) = layout::element(vartype).ok_or(Fail::Code(0))?;
    let dims = u16::try_from(bounds.len()).map_err(|_| Fail::Code(0))?;
    let made = descriptor(machine, Front { dims, vartype: Some(vartype), element, features }, 0)?.ok_or(Fail::Code(0))?;
    let bytes: Vec<u8> = bounds.iter().flat_map(|bound| bound.to_bytes()).collect();
    let array = Array::read(&mut guest(machine), Va::new(made), 0)?;
    guest(machine).write(array.bounds(), &bytes)?;
    if fill(machine, array, bounds)? {
        return Ok(made);
    }
    release(machine, made.wrapping_sub(HIDDEN))?;
    Ok(0)
}

/// 型 `vartype` と、番地 `bounds` の `dims` 個の範囲 (左の次元から) の配列。`iid` は要素の IID の番地 (0 なら決まった IID)。
fn create<M: Blocks>(machine: &mut M, (vartype, dims): (u16, u32), bounds: Va, iid: Va) -> Result<u32, Fail> {
    layout::element(vartype).ok_or(Fail::Code(0))?;
    let dims = u16::try_from(dims).ok().filter(|dims| *dims != 0 && bounds.get() != 0).ok_or(Fail::Code(0))?;
    let mut bounds = bounds_at(&mut guest(machine), bounds, dims)?;
    bounds.reverse();
    let made = apart(machine, vartype, &bounds)?;
    if made != 0 && iid.get() != 0 && layout::hidden(vartype) == layout::HAVE_IID {
        let iid = guest(machine).read_vec(iid, sake_num::host_len(HIDDEN))?;
        guest(machine).write(Va::new(made.wrapping_sub(HIDDEN)), &iid)?;
    }
    Ok(made)
}

/// 型 `vartype` の、下限 `low` で `count` 個の一次元の配列。
fn vector<M: Blocks>(machine: &mut M, vartype: u16, bound: Bound) -> Result<u32, Fail> {
    let (element, features) = layout::element(vartype).ok_or(Fail::Code(0))?;
    let room = vector_room(element, bound).ok_or(Fail::Code(0))?;
    let made = descriptor(machine, Front { dims: 1, vartype: Some(vartype), element, features: features | CREATE_VECTOR }, room)?.ok_or(Fail::Code(0))?;
    let array = Array::read(&mut guest(machine), Va::new(made), 0)?;
    guest(machine).write(array.bounds(), &bound.to_bytes())?;
    array.set_data(&mut guest(machine), after(made, VECTOR_DATA).get())?;
    Ok(made)
}

/// 番地 `array` の配列に新しいデータを持たせる。
fn allocate<M: Blocks>(machine: &mut M, array: Va) -> Result<u32, Fail> {
    let array = Array::read(&mut guest(machine), array, E_INVALIDARG)?;
    let bounds = bounds_at(&mut guest(machine), array.bounds(), array.dims)?;
    Ok(if fill(machine, array, &bounds)? { S_OK } else { E_OUTOFMEMORY })
}

/// `SafeArrayAllocData(配列)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、大きすぎれば E_OUTOFMEMORY の答え
/// - 後: 新しいデータを持たせて S_OK @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_alloc_data<M: Blocks>(mut machine: M, (array,): (Va,)) -> Result<Answer, Halt> {
    settled(allocate(&mut machine, array))
}

/// `SafeArrayAllocDescriptor(次元の数, 出力)`。
///
/// # 契約
/// - 拒む: 0 個か 0xFFFF を超える次元は E_INVALIDARG、NULL の出力は E_POINTER、取れなければ E_OUTOFMEMORY の答え
/// - 後: 型の無い記述を書いて S_OK @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_alloc_descriptor<M: Blocks>(mut machine: M, (Number(dims), out): (Number, Va)) -> Result<Answer, Halt> {
    settled(describe(&mut machine, None, dims, out))
}

/// `SafeArrayAllocDescriptorEx(型, 次元の数, 出力)`。
///
/// # 契約
/// - 拒む: [`safe_array_alloc_descriptor`] と同じ
/// - 後: 型か IID を置いた記述を書いて S_OK @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_alloc_descriptor_ex<M: Blocks>(mut machine: M, (ValueType(vartype), Number(dims), out): (ValueType, Number, Va)) -> Result<Answer, Halt> {
    settled(describe(&mut machine, Some(kind(vartype)), dims, out))
}

/// `SafeArrayCreate(型, 次元の数, 範囲)`。
///
/// # 契約
/// - 拒む: 作れなければ NULL の答え
/// - 後: 決まった IID の、全ての要素が 0 の配列 @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_create<M: Blocks>(mut machine: M, (ValueType(vartype), Number(dims), bounds): (ValueType, Number, Va)) -> Result<Answer, Halt> {
    settled(create(&mut machine, (kind(vartype), dims), bounds, Va::new(0)))
}

/// `SafeArrayCreateEx(型, 次元の数, 範囲, IID か IRecordInfo)`。
///
/// # 契約
/// - 拒む: レコードの IRecordInfo を渡した呼び出しは `Refused`、作れなければ NULL の答え
/// - 後: 全ての要素が 0 の配列 @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn safe_array_create_ex<M: Blocks>(mut machine: M, (ValueType(vartype), Number(dims), bounds, extra): (ValueType, Number, Va, Va)) -> Result<Answer, Halt> {
    if kind(vartype) == VT_RECORD && extra.get() != 0 {
        return Err(Halt::Refused(Oleaut32Case::RecordArray.into()));
    }
    settled(create(&mut machine, (kind(vartype), dims), bounds, extra))
}

/// `SafeArrayCreateVector(型, 下限, 数)`。
///
/// # 契約
/// - 拒む: 作れなければ NULL の答え
/// - 後: 全ての要素が 0 の、データが記述に続く配列 @test(sake::guests samake::the_default_host_matches_windows)
///
/// # Errors
///
/// ヒープの覚えの失敗。
pub fn safe_array_create_vector<M: Blocks>(mut machine: M, (ValueType(vartype), Offset(low), DataLength(count)): (ValueType, Offset, DataLength)) -> Result<Answer, Halt> {
    settled(vector(&mut machine, kind(vartype), Bound { count, low: low.cast_signed() }))
}
