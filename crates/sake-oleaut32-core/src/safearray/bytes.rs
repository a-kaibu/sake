//! 文字列と写し合う、バイトの一次元の配列。

use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::make::{E_OUTOFMEMORY, Heap, apart, guest};
use super::{Array, E_INVALIDARG, Fail, bounds_at};
use crate::cases::Oleaut32Case;
use crate::layout::{Bound, size};

#[cfg(test)]
mod tests;

/// VT_UI1。
const BYTE: u16 = 0x11;

/// バイトの配列 `array` の中身。
///
/// # 契約
/// - 拒む: NULL (Windows が落ちる) と、一次元でない配列は `Refused`
/// - 後: 全ての要素 @test(a_byte_array_gives_back_its_contents)
///
/// # Errors
///
/// 上の拒むものと、読めない番地の access violation。
pub fn contents(heap: Heap<'_>, array: Va) -> Result<Vec<u8>, Fail> {
    let Heap { machine, word } = heap;
    let odd = || Fail::Halt(Halt::Refused(Oleaut32Case::ByteArrayShape.into()));
    if array.get() == 0 {
        return Err(odd());
    }
    let array = Array::read(&mut guest(machine), (array, word), E_INVALIDARG)?;
    if array.dims != 1 {
        return Err(odd());
    }
    let bounds = bounds_at(&mut guest(machine), array.bounds(), array.dims)?;
    let count = size(array.element, &bounds).ok_or(Fail::Code(E_OUTOFMEMORY))?;
    Ok(guest(machine).read_vec(Va::new(array.data), sake_num::host_len(count))?)
}

/// 中身が `contents` の、下限が 0 の新しいバイトの配列。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え
/// - 後: SafeArrayCreate と同じ配列の番地 @test(a_byte_array_gives_back_its_contents)
///
/// # Errors
///
/// 上の拒むもの。
pub fn make(mut heap: Heap<'_>, contents: &[u8]) -> Result<u32, Fail> {
    let count = sake_num::len32(contents.len()).ok_or(Fail::Code(E_OUTOFMEMORY))?;
    let word = heap.word;
    let made = match apart(&mut heap, BYTE, &[Bound { count, low: 0 }]) {
        Ok(0) | Err(Fail::Code(_)) => return Err(Fail::Code(E_OUTOFMEMORY)),
        made => made?,
    };
    let machine = heap.machine;
    let array = Array::read(&mut guest(machine), (Va::new(made), word), E_OUTOFMEMORY)?;
    guest(machine).write(Va::new(array.data), contents)?;
    Ok(made)
}
