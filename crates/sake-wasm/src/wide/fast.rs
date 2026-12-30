//! 速い経路: 64 ビットの番地のアクセスを表 (kome の `SoftTlb<u64>`) で引き、当たれば `env.guest` の領域を直に読み書きする。
//!
//! 32 ビットの形 ([`crate::fast`]) と同じで、違うのは、表の三つの語 (読み出しの頁・書き込みの頁・位置の差) が 8 バイトで、
//! 頁の照合を 64 ビットの番地の全体で行うこと。領域の中の位置は 32 ビットに収まるので、差は下位の 4 バイトだけを足す。
//!
//! ```text
//! block $done (読み出しなら result i64 か v128)
//!   block $slow
//!     (2 バイト以上) 頁の中の位置 > 頁の大きさ − 大きさ なら br $slow
//!     place = 表の先頭 + ((addr >> 12) & (TLB_SLOTS − 1)) × 24
//!     guest[place + 0 (読む) / 8 (書く)] ≠ addr & ~(頁の大きさ − 1) なら br $slow
//!     guest[領域の先頭 + addr + guest[place + 16]] を読む・書く
//!     br $done
//!   end
//!   遅い経路 (呼び手が書いて閉じる)
//! ```

use sake_guestmem::tlb::{TLB_SLOTS, WIDE_ENTRY_BYTES};
use wasm_encoder::{BlockType, Instruction, MemArg, ValType};

use super::Size;
use super::places::{PLACE, REGION, TLB};
use crate::body::Body;
use crate::fast::{IN_PAGE, guest};

/// 読み出しの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Read {
    /// 0 で広げた i64。
    Word(Size),
    /// 16 バイトの v128。
    Vector,
}

/// 速い経路で引くアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Access {
    /// 読んで、値を積む。
    Load(Read),
    /// i64 の局所変数の下位を書く。
    Store(Size, u32),
    /// i64 の局所変数二つを、続く 16 バイトに書く。
    StorePair([u32; 2]),
    /// v128 の局所変数を書く。
    StoreVector(u32),
    /// v128 の局所変数二つを、続く 32 バイトに書く。
    StoreVectors([u32; 2]),
    /// 0 を続く 64 バイトに書く。
    StoreZeros,
}

impl Access {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 触れるバイト数 @flux @test(x64_accesses_take_the_fast_path)
    #[flux_rs::spec(fn(Self) -> u32{v: 1 <= v && v <= 64})]
    pub(super) const fn bytes(self) -> u32 {
        match self {
            Access::Load(Read::Word(size)) | Access::Store(size, _) => size.bytes(),
            Access::Load(Read::Vector) | Access::StorePair(_) | Access::StoreVector(_) => 16,
            Access::StoreVectors(_) => 32,
            Access::StoreZeros => 64,
        }
    }
}

/// 項目の中の、書き込みの頁の印の位置 (読み出しの頁は 0)。
const WRITE_TAG: u32 = 8;
/// 項目の中の、位置の差の位置。
const ADDEND: u32 = 16;

/// `read` の形で読む命令。
pub(super) const fn load(read: Read, memarg: MemArg) -> Instruction<'static> {
    match read {
        Read::Word(Size::B1) => Instruction::I64Load8U(memarg),
        Read::Word(Size::B2) => Instruction::I64Load16U(memarg),
        Read::Word(Size::B4) => Instruction::I64Load32U(memarg),
        Read::Word(Size::B8) => Instruction::I64Load(memarg),
        Read::Vector => Instruction::V128Load(memarg),
    }
}

/// 下位の `size` を書く命令。
pub(super) const fn store(size: Size, memarg: MemArg) -> Instruction<'static> {
    match size {
        Size::B1 => Instruction::I64Store8(memarg),
        Size::B2 => Instruction::I64Store16(memarg),
        Size::B4 => Instruction::I64Store32(memarg),
        Size::B8 => Instruction::I64Store(memarg),
    }
}

/// 局所変数 `addr` の番地への速い経路を書き、遅い経路の前 (`$done` の中) で止める。呼び手は遅い経路と `end` を書く。
///
/// # 契約
/// - 前: `addr` と `Store` の値は i64 の局所変数で、TLB と REGION の局所変数は読んである @caller
/// - 後: 印が最後のバイトの頁に合えば、領域の中を直に読み書きして `$done` へ抜ける命令を足す @test(x64_accesses_take_the_fast_path)
#[flux_rs::spec(fn(&mut Body, Access, u32) -> ())]
pub(super) fn open(code: &mut Body, access: Access, addr: u32) {
    let (tag, done) = match access {
        Access::Load(Read::Word(_)) => (0, BlockType::Result(ValType::I64)),
        Access::Load(Read::Vector) => (0, BlockType::Result(ValType::V128)),
        Access::Store(..) | Access::StorePair(_) | Access::StoreVector(_) | Access::StoreVectors(_) | Access::StoreZeros => (WRITE_TAG, BlockType::Empty),
    };
    code.push(Instruction::Block(done));
    code.push(Instruction::Block(BlockType::Empty));
    code.push(Instruction::LocalGet(TLB));
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I64Const(i64::from(sake_guestmem::PAGE_BITS)));
    code.push(Instruction::I64ShrU);
    code.push(Instruction::I32WrapI64);
    code.push(Instruction::I32Const(TLB_SLOTS.saturating_sub(1).cast_signed()));
    code.push(Instruction::I32And);
    code.push(Instruction::I32Const(WIDE_ENTRY_BYTES.cast_signed()));
    code.push(Instruction::I32Mul);
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalTee(PLACE));
    code.push(Instruction::I64Load(guest(tag, 3)));
    // 最後のバイトの頁と比べる (頁を跨ぐアクセスも外れる: crate::fast)。
    code.push(Instruction::LocalGet(addr));
    if access.bytes() > 1 {
        code.push(Instruction::I64Const(i64::from(access.bytes().saturating_sub(1))));
        code.push(Instruction::I64Add);
    }
    code.push(Instruction::I64Const((!u64::from(IN_PAGE)).cast_signed()));
    code.push(Instruction::I64And);
    code.push(Instruction::I64Ne);
    code.push(Instruction::BrIf(0));
    code.push(Instruction::LocalGet(REGION));
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I32WrapI64);
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalGet(PLACE));
    code.push(Instruction::I32Load(guest(ADDEND, 2)));
    code.push(Instruction::I32Add);
    match access {
        Access::Load(read) => code.push(load(read, guest(0, 0))),
        Access::StoreVector(value) => {
            code.push(Instruction::LocalGet(value));
            code.push(Instruction::V128Store(guest(0, 0)));
        }
        Access::Store(size, value) => {
            code.push(Instruction::LocalGet(value));
            code.push(store(size, guest(0, 0)));
        }
        Access::StorePair([low, high]) => {
            code.push(Instruction::LocalTee(PLACE));
            code.push(Instruction::LocalGet(low));
            code.push(Instruction::I64Store(guest(0, 0)));
            code.push(Instruction::LocalGet(PLACE));
            code.push(Instruction::LocalGet(high));
            code.push(Instruction::I64Store(guest(8, 0)));
        }
        Access::StoreVectors([low, high]) => {
            code.push(Instruction::LocalTee(PLACE));
            code.push(Instruction::LocalGet(low));
            code.push(Instruction::V128Store(guest(0, 0)));
            code.push(Instruction::LocalGet(PLACE));
            code.push(Instruction::LocalGet(high));
            code.push(Instruction::V128Store(guest(16, 0)));
        }
        Access::StoreZeros => {
            code.push(Instruction::LocalSet(PLACE));
            for offset in [0, 16, 32, 48] {
                code.push(Instruction::LocalGet(PLACE));
                code.push(Instruction::V128Const(0));
                code.push(Instruction::V128Store(guest(offset, 0)));
            }
        }
    }
    code.push(Instruction::Br(1));
    code.push(Instruction::End);
}
