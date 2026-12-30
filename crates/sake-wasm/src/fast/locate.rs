//! 番地から表の項目を探す命令。

use wasm_encoder::Instruction;
use crate::abi;
use crate::body::Body;
use super::{Bases, IN_PAGE, SLOT_MASK, base, guest};

/// 項目の中の、位置の差の語の位置。
pub(super) const ADDEND: u32 = 8;

/// 番地 `addr` の頁の表の項目を選び、印 (項目の中の位置 `tag`) が `bytes` バイトのアクセスの最後のバイトの頁と合わなければ `br 0`、合えば領域の中の番地を積む。
/// `entry` は項目の番地を置く作業用の局所変数。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号で、`tag` は [`READ_TAG`] か [`WRITE_TAG`]。すぐ外のブロックは結果を持たない @caller。`bytes` は 1 以上で頁の大きさ以下 @flux
/// - 後: `bytes` バイトの全てが載っている頁の中になければすぐ外のブロックを抜け、あれば `addr` の領域の中の番地を積む命令を足す @test(a_loop_over_data_takes_the_fast_path) @test(byte_and_word_accesses_take_the_fast_path_except_across_pages) @test(an_access_compares_its_page_once)
#[flux_rs::spec(fn(&mut Body, u32, u32, u32{bytes: 1 <= bytes && bytes <= 4096}, u32, Bases) -> ())]
pub(crate) fn locate(code: &mut Body, tag: u32, addr: u32, bytes: u32, entry: u32, bases: Bases) {
    base(code, bases, abi::TLB_BASE);
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I32Const(sake_guestmem::PAGE_BITS.cast_signed()));
    code.push(Instruction::I32ShrU);
    code.push(Instruction::I32Const(SLOT_MASK.cast_signed()));
    code.push(Instruction::I32And);
    code.push(Instruction::I32Const(sake_guestmem::tlb::TLB_ENTRY_BYTES.cast_signed()));
    code.push(Instruction::I32Mul);
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalTee(entry));
    code.push(Instruction::I32Load(guest(tag, 2)));
    code.push(Instruction::LocalGet(addr));
    if bytes > 1 {
        code.push(Instruction::I32Const(bytes.saturating_sub(1).cast_signed()));
        code.push(Instruction::I32Add);
    }
    code.push(Instruction::I32Const((!IN_PAGE).cast_signed()));
    code.push(Instruction::I32And);
    finish_location(code, addr, entry, bases, None);
}

/// 既に `entry` に入っている同じ番地の項目を使い、印だけを確かめ直す。
///
/// # 契約
/// - 前: `entry` は `addr` の頁の表の項目の番地 (先に locate が置いたもの) @caller
/// - 後: locate と同じ。項目を探す命令は省く @test(repeated_accesses_to_one_address_reuse_the_tlb_entry)
#[flux_rs::spec(fn(&mut Body, u32, u32, u32{bytes: 1 <= bytes && bytes <= 4096}, u32, Bases, Option<u32>) -> ())]
pub(super) fn relocate(code: &mut Body, tag: u32, addr: u32, bytes: u32, entry: u32, bases: Bases, known: Option<u32>) {
    code.push(Instruction::LocalGet(entry));
    code.push(Instruction::I32Load(guest(tag, 2)));
    if let Some(known) = known {
        let page = known.wrapping_add(bytes.saturating_sub(1)) & !IN_PAGE;
        code.push(Instruction::I32Const(page.cast_signed()));
    } else {
        code.push(Instruction::LocalGet(addr));
        if bytes > 1 {
            code.push(Instruction::I32Const(bytes.saturating_sub(1).cast_signed()));
            code.push(Instruction::I32Add);
        }
        code.push(Instruction::I32Const((!IN_PAGE).cast_signed()));
        code.push(Instruction::I32And);
    }
    finish_location(code, addr, entry, bases, known);
}

/// 印が一致しなければ遅い経路へ抜ける。一致すれば実際の領域の番地を積む。
#[flux_rs::spec(fn(&mut Body, u32, u32, Bases, Option<u32>) -> ())]
pub(super) fn finish_location(code: &mut Body, addr: u32, entry: u32, bases: Bases, known: Option<u32>) {
    code.push(Instruction::I32Ne);
    code.push(Instruction::BrIf(0));
    base(code, bases, abi::REGION_BASE);
    if let Some(known) = known {
        code.push(Instruction::I32Const(known.cast_signed()));
    } else {
        code.push(Instruction::LocalGet(addr));
    }
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalGet(entry));
    code.push(Instruction::I32Load(guest(ADDEND, 2)));
    code.push(Instruction::I32Add);
}

/// 定数番地の頁の項目・最後のバイトの頁は翻訳時に決める。
/// 動的な TLB の印と位置の差は毎回読む (頁を跨ぐか、マップが変われば従来通り外れる)。
#[flux_rs::spec(fn(&mut Body, u32, u32, u32{bytes: 1 <= bytes && bytes <= 4096}, u32, Bases) -> ())]
pub(super) fn locate_const(code: &mut Body, tag: u32, addr: u32, bytes: u32, entry: u32, bases: Bases) {
    let slot = ((addr >> sake_guestmem::PAGE_BITS) & SLOT_MASK).wrapping_mul(sake_guestmem::tlb::TLB_ENTRY_BYTES);
    let page = addr.wrapping_add(bytes.saturating_sub(1)) & !IN_PAGE;
    base(code, bases, abi::TLB_BASE);
    code.push(Instruction::I32Const(slot.cast_signed()));
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalTee(entry));
    code.push(Instruction::I32Load(guest(tag, 2)));
    code.push(Instruction::I32Const(page.cast_signed()));
    finish_location(code, 0, entry, bases, Some(addr));
}
