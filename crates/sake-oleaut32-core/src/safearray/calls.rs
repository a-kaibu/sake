//! SAFEARRAY の次元・範囲・型・錠・要素の番地の関数。
//!
//! - どの NULL の引数も E_INVALIDARG (SafeArrayGetDim と SafeArrayGetElemsize は 0)。最後のエラーはどれも変えない。
//! - 錠の数は [`MOST_LOCKS`] まで。それ以上の錠と、0 の錠を外すのは E_UNEXPECTED。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::portable::{SafeArrayAt, WordOut};

use super::{settled, Array, DISP_E_BADINDEX, DISP_E_OVERFLOW, E_INVALIDARG, E_UNEXPECTED, Fail, S_OK, after, bounds_at};
use crate::descriptor::bound_at;
use crate::layout::vartype;

#[cfg(test)]
mod tests;

/// 錠の数の上限。
pub const MOST_LOCKS: u32 = 0xFFFF;
/// 32 ビットに収まらない上限の代わりに書く値。
const NO_UPPER: i32 = -1;

/// 記述を読む。NULL の記述と NULL の出力は E_INVALIDARG。
fn described(guest: &mut Guest<'_>, array: SafeArrayAt, out: Va) -> Result<Array, Fail> {
    let array = Array::read(guest, (array.at(), array.width()), E_INVALIDARG)?;
    if out.get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    Ok(array)
}

/// `dim` 番目 (左から 1) の次元の範囲の端を `out` へ書く。
fn edge(guest: &mut Guest<'_>, (array, dim, out): (SafeArrayAt, Number, Va), upper: bool) -> Result<u32, Fail> {
    let array = described(guest, array, out)?;
    let offset = bound_at(array.dims, dim.0, array.word).ok_or(Fail::Code(DISP_E_BADINDEX))?;
    let found = bounds_at(guest, after(array.at, offset), 1)?;
    let &[bound] = found.as_slice() else { return Err(Fail::Code(DISP_E_BADINDEX)) };
    if !upper {
        guest.write(out, &bound.low.to_le_bytes())?;
        return Ok(S_OK);
    }
    if i32::try_from(bound.count).is_err() {
        return Err(Fail::Code(DISP_E_OVERFLOW));
    }
    let high = bound.upper();
    guest.write(out, &high.absent(Absent::OutOfRange, NO_UPPER).to_le_bytes())?;
    Ok(if high.is_some() { S_OK } else { DISP_E_OVERFLOW })
}

/// `SafeArrayGetDim(配列)`。
///
/// # 契約
/// - 後: 次元の数。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない記述は access violation。
pub fn safe_array_get_dim(mut guest: Guest<'_>, (array,): (SafeArrayAt,)) -> Result<Answer, Halt> {
    settled(Array::read(&mut guest, (array.at(), array.width()), 0).map(|array| u32::from(array.dims)))
}

/// `SafeArrayGetElemsize(配列)`。
///
/// # 契約
/// - 後: 要素の大きさ。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない記述は access violation。
pub fn safe_array_get_elemsize(mut guest: Guest<'_>, (array,): (SafeArrayAt,)) -> Result<Answer, Halt> {
    settled(Array::read(&mut guest, (array.at(), array.width()), 0).map(|array| array.element))
}

/// `SafeArrayGetLBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、無い次元は DISP_E_BADINDEX の答え
/// - 後: 下限を書いて S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_get_lbound(mut guest: Guest<'_>, args: (SafeArrayAt, Number, Va)) -> Result<Answer, Halt> {
    settled(edge(&mut guest, args, false))
}

/// `SafeArrayGetUBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: [`safe_array_get_lbound`] の拒むもの
/// - 後: 上限を書いて S_OK。32 ビットに収まらなければ DISP_E_OVERFLOW で、数が 0x7FFFFFFF までなら -1 を書く @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_get_ubound(mut guest: Guest<'_>, args: (SafeArrayAt, Number, Va)) -> Result<Answer, Halt> {
    settled(edge(&mut guest, args, true))
}

/// 配列の型を `out` へ書く。
fn type_of(guest: &mut Guest<'_>, array: SafeArrayAt, out: Va) -> Result<u32, Fail> {
    let array = described(guest, array, out)?;
    let stored = u32::from_le_bytes(guest.read::<4>(Va::new(array.at.wrapping_sub(4)))?);
    let found = vartype(array.features, stored).ok_or(Fail::Code(E_INVALIDARG))?;
    guest.write(out, &found.to_le_bytes())?;
    Ok(S_OK)
}

/// `SafeArrayGetVartype(配列, 出力)`。
///
/// # 契約
/// - 拒む: NULL と、型の分からない配列は E_INVALIDARG の答え
/// - 後: 型を書いて S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_get_vartype(mut guest: Guest<'_>, (array, out): (SafeArrayAt, Va)) -> Result<Answer, Halt> {
    settled(type_of(&mut guest, array, out))
}

/// 配列に錠をかける。
fn lock(guest: &mut Guest<'_>, array: SafeArrayAt) -> Result<Array, Fail> {
    let array = Array::read(guest, (array.at(), array.width()), E_INVALIDARG)?;
    if array.locks >= MOST_LOCKS {
        return Err(Fail::Code(E_UNEXPECTED));
    }
    array.set_locks(guest, array.locks.saturating_add(1))?;
    Ok(array)
}

/// `SafeArrayLock(配列)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、[`MOST_LOCKS`] 以上なら E_UNEXPECTED の答え
/// - 後: 錠の数を一つ増やして S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_lock(mut guest: Guest<'_>, (array,): (SafeArrayAt,)) -> Result<Answer, Halt> {
    settled(lock(&mut guest, array).map(|_| S_OK))
}

/// 配列の錠を一つ外す。
fn unlock(guest: &mut Guest<'_>, array: SafeArrayAt) -> Result<u32, Fail> {
    let array = Array::read(guest, (array.at(), array.width()), E_INVALIDARG)?;
    array.set_locks(guest, array.locks.checked_sub(1).ok_or(Fail::Code(E_UNEXPECTED))?)?;
    Ok(S_OK)
}

/// `SafeArrayUnlock(配列)` と `SafeArrayUnaccessData(配列)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、錠が無ければ E_UNEXPECTED の答え
/// - 後: 錠の数を一つ減らして S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_unlock(mut guest: Guest<'_>, (array,): (SafeArrayAt,)) -> Result<Answer, Halt> {
    settled(unlock(&mut guest, array))
}

/// 配列に錠をかけて、データの番地を `out` へ書く。
fn access(guest: &mut Guest<'_>, array: SafeArrayAt, out: WordOut) -> Result<u32, Fail> {
    if out.at().get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    let array = lock(guest, array)?;
    guest.write(out.at(), &out.width().address(array.data))?;
    Ok(S_OK)
}

/// `SafeArrayAccessData(配列, 出力)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、[`MOST_LOCKS`] 以上なら E_UNEXPECTED の答え (どちらも出力に触れない)
/// - 後: 錠をかけ、データの番地を書いて S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_access_data(mut guest: Guest<'_>, (array, out): (SafeArrayAt, WordOut)) -> Result<Answer, Halt> {
    settled(access(&mut guest, array, out))
}

/// 添字の要素の番地を `out` へ書く。
fn point(guest: &mut Guest<'_>, (array, indices, out): (SafeArrayAt, Va, WordOut)) -> Result<u32, Fail> {
    let array = Array::read(guest, (array.at(), array.width()), E_INVALIDARG)?;
    if indices.get() == 0 || out.at().get() == 0 {
        return Err(Fail::Code(E_INVALIDARG));
    }
    let place = array.element_at(guest, indices.get())?;
    guest.write(out.at(), &out.width().address(place.get()))?;
    Ok(S_OK)
}

/// `SafeArrayPtrOfIndex(配列, 添字, 出力)`。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、データが無ければ E_INVALIDARG、範囲の外なら DISP_E_BADINDEX の答え (どれも出力に触れない)
/// - 後: 要素の番地を書いて S_OK @test(sake::guests sause::the_default_host_matches_windows)
///
/// # Errors
///
/// 読み書きできない番地は access violation。
pub fn safe_array_ptr_of_index(mut guest: Guest<'_>, args: (SafeArrayAt, Va, WordOut)) -> Result<Answer, Halt> {
    settled(point(&mut guest, args))
}
