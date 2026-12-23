//! 速い経路: ブロックの中で、ゲストのメモリの 1・2・4 バイトのアクセスと、SSE と x87 の 8・10・16 バイトのアクセスを表
//! (kome の `SoftTlb`) で引き、当たれば `env.guest` (記憶 1) の領域を直に読み書きする (8・10・16 バイトの読み出しは
//! 受け渡しの領域 [`abi::SCRATCH`] へ写す)。外れたら、呼び手が続けて書く遅い経路 (メモリの import) を通る。
//!
//! 生成する形 (`addr` は番地の局所変数、`entry` は作業用の局所変数):
//!
//! ```text
//! block $done (読み出しなら result i32)
//!   block $slow
//!     entry = TLB_BASE + ((addr >> 12) & (TLB_SLOTS − 1)) × 12
//!     guest[entry + 0 (読む) / 4 (書く)] ≠ (addr + 幅 − 1) & ~(頁の大きさ − 1) なら br $slow
//!     guest[REGION_BASE + addr + guest[entry + 8]] を読む・書く
//!     br $done
//!   end
//!   遅い経路 (呼び手が書く。読み出しなら値を一つ積む)
//! end
//! ```
//!
//! 印と比べるのは最後のバイトの頁なので、頁を跨ぐアクセスも同じ一度の比較で外れる: 項目は最初のバイトの頁で選び、
//! 項目には番号の下位がその項目の番号と同じ頁しか載らないので、次の頁の印がそこにあることは無い。
//!
//! 表の印 (読み出しの頁・書き込みの頁) は、載せていない側が [`sake_guestmem::tlb::TLB_NEVER`] で、頁の先頭の
//! 番地とは決して一致しない。翻訳したコードの頁は書き込みの側を載せない (kome の `protect_code`)
//! ので、命令のバイトへの書き込みは必ず遅い経路を通り、[`crate::abi::Stored::Code`]・見張り・
//! 世代の数え方はそのまま成り立つ。

use sake_cpu::Width;
use sake_ssa::ir::Span;
use wasm_encoder::{BlockType, Instruction, MemArg, MemArgTarget, ValType};

use crate::abi;
use crate::body::Body;
use crate::emit::at;

use sake_guestmem::PAGE;
const _: () = assert!(PAGE == 4096, "表の一項目は 4 KiB の頁");
/// 頁の中の位置のビット。
pub(crate) const IN_PAGE: u32 = PAGE - 1;
/// 項目の番号のビット (頁の番号の下位)。
const SLOT_MASK: u32 = sake_guestmem::tlb::TLB_SLOTS - 1;

/// `env.guest` (記憶 1) の読み書きの即値。
#[flux_rs::spec(fn(u32, u32) -> MemArg)]
pub(crate) fn guest(offset: u32, align: u32) -> MemArg {
    MemArg { offset: u64::from(offset), align, target: MemArgTarget::Memory(1), ordering: None }
}

/// 速い経路で引くアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    /// `width` を読む (値を一つ積む)。
    Load(Width),
    /// 局所変数 `value` の下位 `width` を書く。
    Store(Width, u32),
    /// 8・10・16 バイトを読み、受け渡しの領域へ写す (値は積まない)。
    LoadWide(Span),
    /// 値の局所変数 `wide` (下位から、大きさの分だけ) を書く。
    StoreWide(Span, Wide),
    /// x87 の 80 ビットの値 (仮数の i64、符号と指数の i32 の局所変数) の 10 バイトを書く。
    StoreTen {
        /// 仮数の局所変数。
        significand: u32,
        /// 符号と指数の局所変数 (下位 16 ビット)。
        exponent: u32,
    },
}

/// 広い書き込みの値の局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wide {
    /// i32 の 32 ビットの欄 (下位から、大きさの欄の数だけ)。
    Lanes([u32; 4]),
    /// i64 の 64 ビットの半分 (下位から、大きさの 8 バイトの数だけ: 最適化の段の XMM の半分)。
    Halves([u32; 2]),
}

impl Access {
    /// アクセスのバイト数。
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 2 || v == 4 || v == 8 || v == 10 || v == 16})]
    const fn bytes(self) -> u32 {
        match self {
            Access::Load(width) | Access::Store(width, _) => width.bytes(),
            Access::LoadWide(span) | Access::StoreWide(span, _) => span.bytes(),
            Access::StoreTen { .. } => Span::Ten.bytes(),
        }
    }

    /// 項目の中の印の位置 (読み出しの頁か書き込みの頁)。
    #[flux_rs::spec(fn(Self) -> u32{v: v == 0 || v == 4})]
    const fn tag(self) -> u32 {
        match self {
            Access::Load(_) | Access::LoadWide(_) => READ_TAG,
            Access::Store(..) | Access::StoreWide(..) | Access::StoreTen { .. } => WRITE_TAG,
        }
    }
}

/// 表の先頭と領域の先頭 ([`abi::TLB_BASE`]・[`abi::REGION_BASE`]) の読み方: 呼び出しごとに状態の記憶から
/// 読むか、ブロックの入口で読んだ局所変数 (表の先頭, 領域の先頭) から読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bases {
    /// アクセスごとに状態の記憶から読む。
    State,
    /// 局所変数から読む (ブロックの入口で [`load_bases`] が置いた)。
    Locals {
        /// 表の先頭の局所変数。
        tlb: u32,
        /// 領域の先頭の局所変数。
        region: u32,
    },
}

/// 表の先頭と領域の先頭を状態の記憶から局所変数 `bases` へ読む。
///
/// # 契約
/// - 後: Locals なら表の先頭と領域の先頭を状態の記憶からその局所変数へ読む命令、State なら何も足さない @test(the_fast_path_bases_are_read_once_per_block)
/// - 変える: code.bytes, code.depth
pub(crate) fn load_bases(code: &mut Body, bases: Bases) {
    if let Bases::Locals { tlb, region } = bases {
        for (local, offset) in [(tlb, abi::TLB_BASE), (region, abi::REGION_BASE)] {
            code.push(Instruction::I32Const(0));
            code.push(Instruction::I32Load(at(offset, 2)));
            code.push(Instruction::LocalSet(local));
        }
    }
}

/// 状態の記憶の `offset` の語 (`bases` が局所変数ならその局所変数) を積む。
#[flux_rs::spec(fn(&mut Body, Bases, u32) -> ())]
fn base(code: &mut Body, bases: Bases, offset: u32) {
    match bases {
        Bases::Locals { tlb, region: _ } if offset == abi::TLB_BASE => code.push(Instruction::LocalGet(tlb)),
        Bases::Locals { tlb: _, region } if offset == abi::REGION_BASE => code.push(Instruction::LocalGet(region)),
        Bases::Locals { .. } | Bases::State => {
            code.push(Instruction::I32Const(0));
            code.push(Instruction::I32Load(at(offset, 2)));
        }
    }
}

/// 項目の中の、読み出しの頁の印の位置。
pub(crate) const READ_TAG: u32 = 0;
/// 項目の中の、書き込みの頁の印の位置。
pub(crate) const WRITE_TAG: u32 = 4;
/// 項目の中の、位置の差の語の位置。
const ADDEND: u32 = 8;

/// 番地 `addr` の頁の表の項目を選び、印 (項目の中の位置 `tag`) が `bytes` バイトのアクセスの最後のバイトの頁と合わなければ `br 0`、合えば領域の中の番地を積む。
/// `entry` は項目の番地を置く作業用の局所変数。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号で、`tag` は [`READ_TAG`] か [`WRITE_TAG`]。すぐ外のブロックは結果を持たない @caller。`bytes` は 1 以上で頁の大きさ以下 @flux
/// - 後: `bytes` バイトの全てが載っている頁の中になければすぐ外のブロックを抜け、あれば `addr` の領域の中の番地を積む命令を足す @test(a_loop_over_data_takes_the_fast_path) @test(byte_and_word_accesses_take_the_fast_path_except_across_pages) @test(an_access_compares_its_page_once)
/// - 変える: code.bytes, code.depth
///
/// 篩型で絞らない: 局所変数の番号の確かさは呼ぶ側の責任 (前の契約は caller)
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

/// 印が一致しなければ遅い経路へ抜ける。一致すれば実際の領域の番地を積む。
#[flux_rs::spec(fn(&mut Body, u32, u32, Bases, Option<u32>) -> ())]
fn finish_location(code: &mut Body, addr: u32, entry: u32, bases: Bases, known: Option<u32>) {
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
fn locate_const(code: &mut Body, tag: u32, addr: u32, bytes: u32, entry: u32, bases: Bases) {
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

/// 速い経路を書き、遅い経路の前 (`$done` の中、`$slow` の後) で止める。呼び手は遅い経路を書いてから
/// [`close`] を呼ぶ。遅い経路の中の分岐から見ると、外のブロックが一つ増えている。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号で、`Store` の値も i32 の局所変数 @caller
/// - 後: 速い経路を書く: 頁の番号の下位で表の項目を選び、印が最後のバイトの頁に合えば領域の中を直に読み書きして `$done` へ抜ける。合わなければ遅い経路の前 (`$done` の中、`$slow` の後) で止まる。呼び手は遅い経路を書いてから close を呼ぶ @test(a_loop_over_data_takes_the_fast_path) @test(byte_and_word_accesses_take_the_fast_path_except_across_pages)
/// - 変える: code.bytes, code.depth
///
/// 篩型で絞らない: 局所変数の番号の確かさは呼ぶ側の責任 (前の契約は caller)
#[flux_rs::spec(fn(&mut Body, Access, u32, u32, Bases) -> ())]
pub(crate) fn open(code: &mut Body, access: Access, addr: u32, entry: u32, bases: Bases) {
    open_known(code, access, addr, entry, bases, None);
}

/// 番地の局所変数が定数と分かっていれば TLB の項目と印を翻訳時に決める。
/// 動的な TLB の読み出し、保護、頁の跨ぎ、遅い経路は同じ。
#[flux_rs::spec(fn(&mut Body, Access, u32, u32, Bases, Option<u32>) -> ())]
pub(crate) fn open_known(code: &mut Body, access: Access, addr: u32, entry: u32, bases: Bases, known: Option<u32>) {
    code.push(Instruction::Block(match access {
        Access::Load(_) => BlockType::Result(ValType::I32),
        Access::Store(..) | Access::LoadWide(_) | Access::StoreWide(..) | Access::StoreTen { .. } => BlockType::Empty,
    }));
    code.push(Instruction::Block(BlockType::Empty));
    if let Some(known) = known {
        locate_const(code, access.tag(), known, access.bytes(), entry, bases);
    } else {
        locate(code, access.tag(), addr, access.bytes(), entry, bases);
    }
    match access {
        Access::Load(Width::W8) => code.push(Instruction::I32Load8U(guest(0, 0))),
        Access::Load(Width::W16) => code.push(Instruction::I32Load16U(guest(0, 0))),
        Access::Load(Width::W32) => code.push(Instruction::I32Load(guest(0, 0))),
        Access::Store(width, value) => {
            code.push(Instruction::LocalGet(value));
            code.push(match width {
                Width::W8 => Instruction::I32Store8(guest(0, 0)),
                Width::W16 => Instruction::I32Store16(guest(0, 0)),
                Width::W32 => Instruction::I32Store(guest(0, 0)),
            });
        }
        // 領域の中の番地を作業用の局所変数 (表の項目の番地はもう要らない) に置き、8 バイトずつ (10 バイトの
        // 終わりは 2 バイト) 受け渡しの領域へ写す。
        Access::LoadWide(Span::Sixteen) => {
            // The TLB has already checked the full sixteen-byte span. A
            // single vector transfer retains all 128 bits, avoids two
            // separate half copies, and touches the same scratch bytes.
            code.push(Instruction::LocalSet(entry));
            code.push(Instruction::I32Const(0));
            code.push(Instruction::LocalGet(entry));
            code.push(Instruction::V128Load(guest(0, 0)));
            code.push(Instruction::V128Store(at(abi::SCRATCH, 4)));
        }
        Access::LoadWide(span @ (Span::Eight | Span::Ten)) => {
            code.push(Instruction::LocalSet(entry));
            for at in (0..span.bytes()).step_by(8) {
                code.push(Instruction::I32Const(0));
                code.push(Instruction::LocalGet(entry));
                code.push(if span.bytes().saturating_sub(at) < 8 { Instruction::I64Load16U(guest(at, 0)) } else { Instruction::I64Load(guest(at, 0)) });
                code.push(Instruction::I64Store(at_scratch(at)));
            }
        }
        Access::StoreTen { significand, exponent } => {
            code.push(Instruction::LocalTee(entry));
            code.push(Instruction::LocalGet(significand));
            code.push(Instruction::I64Store(guest(0, 0)));
            code.push(Instruction::LocalGet(entry));
            code.push(Instruction::LocalGet(exponent));
            code.push(Instruction::I32Store16(guest(8, 0)));
        }
        Access::StoreWide(Span::Sixteen, Wide::Lanes(lanes)) => {
            // The checked address is already on the stack. Assemble the
            // four little-endian lanes and store the full width once.
            for (i, lane) in (0u8..).zip(lanes) {
                code.push(Instruction::LocalGet(lane));
                code.push(if i == 0 { Instruction::I32x4Splat } else { Instruction::I32x4ReplaceLane(i) });
            }
            code.push(Instruction::V128Store(guest(0, 0)));
        }
        Access::StoreWide(Span::Sixteen, Wide::Halves([low, high])) => {
            code.push(Instruction::LocalGet(low));
            code.push(Instruction::I64x2Splat);
            code.push(Instruction::LocalGet(high));
            code.push(Instruction::I64x2ReplaceLane(1));
            code.push(Instruction::V128Store(guest(0, 0)));
        }
        Access::StoreWide(span @ (Span::Eight | Span::Ten), Wide::Lanes(lanes)) => {
            code.push(Instruction::LocalSet(entry));
            for (at, lane) in (0..u32::from(span.lanes())).zip(lanes) {
                code.push(Instruction::LocalGet(entry));
                code.push(Instruction::LocalGet(lane));
                code.push(Instruction::I32Store(guest(at.saturating_mul(4), 0)));
            }
        }
        Access::StoreWide(span @ (Span::Eight | Span::Ten), Wide::Halves(halves)) => {
            code.push(Instruction::LocalSet(entry));
            for (at, half) in (0..span.bytes()).step_by(8).zip(halves) {
                code.push(Instruction::LocalGet(entry));
                code.push(Instruction::LocalGet(half));
                code.push(Instruction::I64Store(guest(at, 0)));
            }
        }
    }
    code.push(Instruction::Br(1));
    code.push(Instruction::End);
}

/// 受け渡しの領域の `offset` バイト目の 8 バイトの読み書きの即値 (状態の記憶)。
#[flux_rs::spec(fn(u32) -> MemArg)]
pub(crate) fn at_scratch(offset: u32) -> MemArg {
    at(abi::SCRATCH.saturating_add(offset), 3)
}

/// 遅い経路の後: `$done` を閉じる。
pub(crate) fn close(code: &mut Body) {
    code.push(Instruction::End);
}
