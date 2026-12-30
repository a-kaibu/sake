//! 他の関数が BSTR を読む・作る・放す時の手順。決まりは [`super::calls`]。

use sake_geom::Span;
use sake_num::{Absent, OrAbsent};
use sake_winapi::alloc::Blocks;
use sake_winapi::bstr::{block_of, byte_room, write};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, refuse_fault};

use super::calls::{length, source};
use crate::cases::Oleaut32Case;
use crate::safearray::Fail;
use crate::safearray::make::{E_OUTOFMEMORY, guest};

#[cfg(test)]
mod tests;

/// BSTR `string` の中身のバイト。NULL は空。
///
/// # 契約
/// - 拒む: 長さを読めなければ access violation、読めない中身は `Refused`
/// - 後: 前の語の数だけのバイト @test(a_made_string_reads_back)
///
/// # Errors
///
/// 上の拒むもの。
pub fn contents(machine: &mut dyn Blocks, string: Va) -> Result<Vec<u8>, Fail> {
    let mut memory = guest(machine);
    let bytes = length(&mut memory, string)?;
    Ok(source(&mut memory, string, bytes)?.absent_default(Absent::Omitted))
}

/// 中身が `contents` の新しい BSTR。
///
/// # 契約
/// - 拒む: 断られる長さは E_OUTOFMEMORY の答え (最後のエラーは元のまま)、ヒープに入らなければ ERROR_NOT_ENOUGH_MEMORY で E_OUTOFMEMORY
/// - 後: 中身を写した BSTR で、最後のエラーは 0 @test(a_made_string_reads_back)
///
/// # Errors
///
/// 上の拒むもの。
pub fn made(machine: &mut dyn Blocks, contents: &[u8]) -> Result<u32, Fail> {
    let refused = Fail::Code(E_OUTOFMEMORY);
    let bytes = sake_num::len32(contents.len()).ok_or(refused)?;
    let size = byte_room(bytes).ok_or(refused)?;
    let Some(block) = machine.take(size, false)? else {
        machine.keep_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Err(refused);
    };
    let string = refuse_fault(write(&mut guest(machine), Span { start: block, len: bytes }, Some(contents)), Oleaut32Case::BstrUnreadable)?;
    machine.keep_error(WinError::SUCCESS)?;
    Ok(string)
}

/// BSTR `string` を放す。
///
/// # 契約
/// - 拒む: NULL でも BSTR でもない番地は `Refused`
/// - 後: NULL なら何もしない。他はブロックを解放して最後のエラーを 0 にする @test(a_made_string_reads_back)
///
/// # Errors
///
/// 上の拒むもの。
pub fn release(machine: &mut dyn Blocks, string: Va) -> Result<(), Halt> {
    let Some(block) = block_of(string.get()) else { return Ok(()) };
    if !machine.give(block)? {
        return Err(Halt::Refused(Oleaut32Case::BstrNotAllocated.into()));
    }
    machine.keep_error(WinError::SUCCESS)
}
