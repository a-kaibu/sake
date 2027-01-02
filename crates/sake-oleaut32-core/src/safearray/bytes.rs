//! 文字列と写し合う、バイトの一次元の配列。

use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::make::{E_OUTOFMEMORY, Heap, apart, bare, guest};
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

/// 作る一次元の配列の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 下限が 0 の VT_UI1。
    Bytes,
    /// 型を持たない記述の、要素の大きさが `size` で下限が `low` の配列。
    Bare {
        /// 要素の大きさ。
        size: u32,
        /// 下限。
        low: i32,
    },
}

/// 中身が `contents` の、新しい一次元の配列。要素の数は `contents` の長さを要素の大きさで割ったもの。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え
/// - 後: 全ての要素が `contents` の配列の番地 @test(a_byte_array_gives_back_its_contents)
///
/// # Errors
///
/// 上の拒むもの。
pub fn make(mut heap: Heap<'_>, shape: Shape, contents: &[u8]) -> Result<u32, Fail> {
    let (size, low) = match shape {
        Shape::Bytes => (1, 0),
        Shape::Bare { size, low } => (size, low),
    };
    let count = sake_num::len32(contents.len()).and_then(|length| length.checked_div(size)).ok_or(Fail::Code(E_OUTOFMEMORY))?;
    let word = heap.word;
    let bound = Bound { count, low };
    let made = match shape {
        Shape::Bytes => apart(&mut heap, BYTE, &[bound]),
        Shape::Bare { .. } => bare(&mut heap, size, bound),
    };
    let made = match made {
        Ok(0) | Err(Fail::Code(_)) => return Err(Fail::Code(E_OUTOFMEMORY)),
        made => made?,
    };
    let machine = heap.machine;
    let array = Array::read(&mut guest(machine), (Va::new(made), word), E_OUTOFMEMORY)?;
    guest(machine).write(Va::new(array.data), contents)?;
    Ok(made)
}
