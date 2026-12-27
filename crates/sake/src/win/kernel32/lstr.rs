//! kernel32 の文字列の関数 (`lstrcpyA`・`lstrcpyW`・`lstrcpynA`・`lstrcpynW`・`lstrlenA`・`lstrlenW`・`lstrcatA`)。
//!
//! Windows はこれらを例外を捕まえる枠の中で一バイトずつ読み書きし、読めない・書けないアドレスに
//! 着いたらそこで止めて 0 (NULL) を返す。止まるまでに書いたバイトは残る (guest/lstr.golden の
//! cpy.edge・cpy.edge_from・cpyn.edge)。最後のエラーは変えない。

use crate::win::abi;
use crate::guest::Va;
use sake_cpu::exec::MemFault;
use crate::win::encoding::Encoding;

/// `encoding` の次の単位の番地。
///
/// # 契約
/// - 後: 一単位のバイト数だけ後ろ (32 ビットで回る) @kani(lstrcpy_unit_ends)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[must_use]
pub const fn next_unit(encoding: Encoding, at: Va) -> Va {
    match encoding {
        Encoding::Ansi => at.wrapping_add(1),
        Encoding::Wide => at.wrapping_add(2),
    }
}

/// 0 で終わる `encoding` の列の長さを数える。
#[flux_rs::spec(fn(&mut abi::Batch, Encoding, u32) -> Result<u32, MemFault>)]
pub fn length_of(mem: &mut abi::Batch<'_, '_>, encoding: Encoding, text: u32) -> Result<u32, MemFault> {
    let mut at = Va::new(text);
    let mut len = 0u32;
    loop {
        let mut one = [0u8; 2];
        let Some(part) = one.get_mut(..encoding.unit_len()) else { return Ok(len) };
        mem.read(at, part)?;
        if encoding.ends(one) {
            return Ok(len);
        }
        at = next_unit(encoding, at);
        len = len.wrapping_add(1);
    }
}

#[cfg(kani)]
mod proofs;
