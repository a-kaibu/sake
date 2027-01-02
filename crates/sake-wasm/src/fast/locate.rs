//! 番地から表の項目を探す命令。

use wasm_encoder::Instruction;
use crate::abi;
use crate::body::Body;
use super::{Bases, IN_PAGE, SLOT_DOWN, SLOT_MASK, SLOT_UP, base, guest};

/// 項目の中の、位置の差の語の位置。
pub(super) const ADDEND: u32 = 8;

/// 番地 `addr` の頁の表の項目の番地を積む (項目の中身は読まない)。
#[flux_rs::spec(fn(&mut Body, u32, Bases) -> ())]
fn entry_on_stack(code: &mut Body, addr: u32, bases: Bases) {
    base(code, bases, abi::TLB_BASE);
    code.push(Instruction::LocalGet(addr));
    // `(addr >> 12) & SLOT_MASK` と同じ値。即値がどちらも 1 バイトで、マスクを積むより短い。
    code.push(Instruction::I32Const(SLOT_UP.cast_signed()));
    code.push(Instruction::I32Shl);
    code.push(Instruction::I32Const(SLOT_DOWN.cast_signed()));
    code.push(Instruction::I32ShrU);
    code.push(Instruction::I32Const(sake_guestmem::tlb::TLB_ENTRY_BYTES.cast_signed()));
    code.push(Instruction::I32Mul);
    code.push(Instruction::I32Add);
}

/// 番地 `addr` の頁の表の項目を選び、印 (項目の中の位置 `tag`) が `bytes` バイトのアクセスの最後のバイトの頁と合わなければ `br 0`、合えば領域の中の番地を積む。
/// `entry` は項目の番地を置く作業用の局所変数。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号で、`tag` は [`READ_TAG`] か [`WRITE_TAG`]。すぐ外のブロックは結果を持たない @caller。`bytes` は 1 以上で頁の大きさ以下 @flux
/// - 後: `bytes` バイトの全てが載っている頁の中になければすぐ外のブロックを抜け、あれば `addr` の領域の中の番地を積む命令を足す @test(a_loop_over_data_takes_the_fast_path) @test(byte_and_word_accesses_take_the_fast_path_except_across_pages) @test(an_access_compares_its_page_once)
#[flux_rs::spec(fn(&mut Body, u32, u32, u32{bytes: 1 <= bytes && bytes <= 4096}, u32, Bases) -> ())]
pub(crate) fn locate(code: &mut Body, tag: u32, addr: u32, bytes: u32, entry: u32, bases: Bases) {
    entry_on_stack(code, addr, bases);
    code.push(Instruction::LocalTee(entry));
    code.push(Instruction::I32Load(guest(tag, 2)));
    access_page(code, addr, bytes);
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
        access_page(code, addr, bytes);
    }
    finish_location(code, addr, entry, bases, known);
}

/// 番地 `addr` の頁の表の項目の番地を `entry` へ計算する命令を足す (項目の中身は読まない)。
/// 周で変わらない番地なら周の前に一度だけ計算し、周の中では [`relocate`] がこの局所変数を読むだけで済む。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号 @caller
/// - 後: `entry` に `addr` の頁の表の項目の番地を計算する命令を足す @test(repeated_accesses_to_one_address_reuse_the_tlb_entry)
#[flux_rs::spec(fn(&mut Body, u32, u32, Bases) -> ())]
fn entry_address(code: &mut Body, addr: u32, entry: u32, bases: Bases) {
    entry_on_stack(code, addr, bases);
    code.push(Instruction::LocalSet(entry));
}

/// 周で変わらない番地 `addr` の、`bytes` バイトのアクセスに使う三つを周の前に計算する:
/// 表の項目の番地 (`entry`)・アクセスの最後のバイトの頁 (`page`)・領域の先頭に番地を足したもの (`region`)。
///
/// # 契約
/// - 前: `addr`・`entry`・`page`・`region` は i32 の局所変数の番号で、`bytes` は 1 以上で頁の大きさ以下 @caller
/// - 後: 三つの局所変数に計算する命令を足す @test(repeated_accesses_to_one_address_reuse_the_tlb_entry)
#[flux_rs::spec(fn(&mut Body, u32, u32{bytes: 1 <= bytes && bytes <= 4096}, u32, u32, u32, Bases) -> ())]
pub(crate) fn hoist_address(code: &mut Body, addr: u32, bytes: u32, entry: u32, page: u32, region: u32, bases: Bases) {
    entry_address(code, addr, entry, bases);
    access_page(code, addr, bytes);
    code.push(Instruction::LocalSet(page));
    base(code, bases, abi::REGION_BASE);
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalSet(region));
}

/// 周の前に計算した三つ (`entry`・`page`・`region`、[`hoist_address`]) を使うアクセス:
/// 印を読み直して確かめ、一致すれば領域の中の番地を積む。項目の中身は変わりうるので読み直す。
///
/// # 契約
/// - 前: `entry`・`page`・`region` は hoist_address が計算した局所変数 @caller
/// - 後: relocate と同じ @test(repeated_accesses_to_one_address_reuse_the_tlb_entry)
#[flux_rs::spec(fn(&mut Body, u32, u32, u32, u32) -> ())]
pub(super) fn relocate_ready(code: &mut Body, tag: u32, entry: u32, page: u32, region: u32) {
    code.push(Instruction::LocalGet(entry));
    code.push(Instruction::I32Load(guest(tag, 2)));
    code.push(Instruction::LocalGet(page));
    code.push(Instruction::I32Ne);
    code.push(Instruction::BrIf(0));
    code.push(Instruction::LocalGet(region));
    code.push(Instruction::LocalGet(entry));
    code.push(Instruction::I32Load(guest(ADDEND, 2)));
    code.push(Instruction::I32Add);
}

/// 動的な番地の、アクセスの最後のバイトの頁を積む。
#[flux_rs::spec(fn(&mut Body, u32, u32{bytes: 1 <= bytes && bytes <= 4096}) -> ())]
fn access_page(code: &mut Body, addr: u32, bytes: u32) {
    code.push(Instruction::LocalGet(addr));
    if bytes > 1 {
        code.push(Instruction::I32Const(bytes.saturating_sub(1).cast_signed()));
        code.push(Instruction::I32Add);
    }
    code.push(Instruction::I32Const((!IN_PAGE).cast_signed()));
    code.push(Instruction::I32And);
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
