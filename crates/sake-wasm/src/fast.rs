//! 速い経路: ブロックの中で、ゲストのメモリの 1・2・4 バイトのアクセスと、SSE の 8・16 バイトのアクセスを表
//! (kome の `SoftTlb`) で引き、当たれば `env.guest` (記憶 1) の領域を直に読み書きする (8・16 バイトの読み出しは
//! 受け渡しの領域 [`abi::SCRATCH`] へ写す)。外れたら、呼び手が続けて書く遅い経路 (メモリの import) を通る。
//!
//! 生成する形 (`addr` は番地の局所変数、`entry` は作業用の局所変数):
//!
//! ```text
//! block $done (読み出しなら result i32、v128 の下位への読み出しなら result v128)
//!   block $slow
//!     (2・4 バイト) 頁の中の位置 > 頁の大きさ − 幅 なら br $slow   ;; 頁を跨ぐ
//!     entry = TLB_BASE + ((addr >> 12) & (TLB_SLOTS − 1)) × 12
//!     guest[entry + 0 (読む) / 4 (書く)] ≠ addr & ~(頁の大きさ − 1) なら br $slow
//!     guest[REGION_BASE + addr + guest[entry + 8]] を読む・書く
//!     br $done
//!   end
//!   遅い経路 (呼び手が書く。読み出しなら値を一つ積む)
//! end
//! ```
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
const IN_PAGE: u32 = PAGE - 1;
/// 項目の番号のビット (頁の番号の下位)。
const SLOT_MASK: u32 = sake_guestmem::tlb::TLB_SLOTS - 1;

/// `env.guest` (記憶 1) の読み書きの即値。
///
/// # 契約
/// - 後: ゲストの記憶 `env.guest` (記憶 1) の `offset` への、揃え `align` の読み書きの即値
///
/// 篩型で絞らない: 番地と揃えはどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32, u32) -> MemArg)]
fn guest(offset: u32, align: u32) -> MemArg {
    MemArg { offset: u64::from(offset), align, target: MemArgTarget::Memory(1), ordering: None }
}

/// 速い経路で引くアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    /// `width` を読む (値を一つ積む)。
    Load(Width),
    /// 局所変数 `value` の下位 `width` を書く。
    Store(Width, u32),
    /// 8・16 バイトを読み、受け渡しの領域へ写す (値は積まない)。
    LoadWide(Span),
    /// 値の局所変数 `wide` (下位から、大きさの分だけ) を書く。
    StoreWide(Span, Wide),
    /// v128 の下位の `Low` を読む (残りの欄を 0 にした v128 を一つ積む)。
    LoadLow(Low),
    /// v128 の局所変数の下位の `Low` を書く。
    StoreLow(Low, u32),
}

/// v128 の下位から読み書きする大きさ (MMX の命令のメモリの相手)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Low {
    /// 4 バイト。
    Four,
    /// 8 バイト。
    Eight,
}

impl Low {
    /// # 契約
    /// - 後: バイト数 @flux
    #[flux_rs::spec(fn(Self) -> u32{v: v == 4 || v == 8})]
    pub(crate) const fn bytes(self) -> u32 {
        match self {
            Low::Four => 4,
            Low::Eight => 8,
        }
    }

    /// 番地から読み、残りの欄を 0 にした v128 を積む命令。
    ///
    /// # 契約
    /// - 後: 即値 `memarg` の load32_zero か load64_zero
    pub(crate) const fn reading(self, memarg: MemArg) -> Instruction<'static> {
        match self {
            Low::Four => Instruction::V128Load32Zero(memarg),
            Low::Eight => Instruction::V128Load64Zero(memarg),
        }
    }

    /// v128 の最下位の欄を番地へ書く命令。
    ///
    /// # 契約
    /// - 後: 即値 `memarg` の欄 0 の store32_lane か store64_lane
    pub(crate) const fn writing(self, memarg: MemArg) -> Instruction<'static> {
        match self {
            Low::Four => Instruction::V128Store32Lane { memarg, lane: 0 },
            Low::Eight => Instruction::V128Store64Lane { memarg, lane: 0 },
        }
    }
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
    /// # 契約
    /// - 後: アクセスのバイト数 @flux
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 2 || v == 4 || v == 8 || v == 16})]
    pub(crate) const fn bytes(self) -> u32 {
        match self {
            Access::Load(width) | Access::Store(width, _) => width.bytes(),
            Access::LoadWide(span) | Access::StoreWide(span, _) => span.bytes(),
            Access::LoadLow(low) | Access::StoreLow(low, _) => low.bytes(),
        }
    }

    /// 項目の中の印の位置 (読み出しの頁か書き込みの頁)。
    ///
    /// # 契約
    /// - 後: 項目の中の印の位置 (読み出しは 0、書き込みは 4) @flux
    #[flux_rs::spec(fn(Self) -> u32{v: v == 0 || v == 4})]
    const fn tag(self) -> u32 {
        match self {
            Access::Load(_) | Access::LoadWide(_) | Access::LoadLow(_) => 0,
            Access::Store(..) | Access::StoreWide(..) | Access::StoreLow(..) => 4,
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
///
/// # 契約
/// - 後: State なら状態の記憶の offset の語を、Locals なら offset に当たる局所変数を積む命令
/// - 変える: code.bytes, code.depth
///
/// 篩型で絞らない: 番地はどの値でも (命令を書くだけ)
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

/// 項目の中の、位置の差の語の位置。
const ADDEND: u32 = 8;

/// 速い経路を書き、遅い経路の前 (`$done` の中、`$slow` の後) で止める。呼び手は遅い経路を書いてから
/// [`close`] を呼ぶ。遅い経路の中の分岐から見ると、外のブロックが一つ増えている。
///
/// # 契約
/// - 前: `addr` と `entry` は i32 の局所変数の番号で、`Store` の値も i32 の、`StoreLow` の値は v128 の局所変数 @caller
/// - 後: 速い経路を書く: 頁の番号の下位で表の項目を選び、印が頁に合い頁をまたがなければ領域の中を直に読み書きして `$done` へ抜ける。合わなければ遅い経路の前 (`$done` の中、`$slow` の後) で止まる。呼び手は遅い経路を書いてから close を呼ぶ @test(a_loop_over_data_takes_the_fast_path) @test(byte_and_word_accesses_take_the_fast_path_except_across_pages)
/// - 変える: code.bytes, code.depth
///
/// 篩型で絞らない: 局所変数の番号の確かさは呼ぶ側の責任 (前の契約は caller)
#[flux_rs::spec(fn(&mut Body, Access, u32, u32, Bases) -> ())]
pub(crate) fn open(code: &mut Body, access: Access, addr: u32, entry: u32, bases: Bases) {
    code.push(Instruction::Block(match access {
        Access::Load(_) => BlockType::Result(ValType::I32),
        Access::LoadLow(_) => BlockType::Result(ValType::V128),
        Access::Store(..) | Access::LoadWide(_) | Access::StoreWide(..) | Access::StoreLow(..) => BlockType::Empty,
    }));
    code.push(Instruction::Block(BlockType::Empty));
    let bytes = access.bytes();
    if bytes != 1 {
        code.push(Instruction::LocalGet(addr));
        code.push(Instruction::I32Const(IN_PAGE.cast_signed()));
        code.push(Instruction::I32And);
        code.push(Instruction::I32Const(PAGE.saturating_sub(bytes).cast_signed()));
        code.push(Instruction::I32GtU);
        code.push(Instruction::BrIf(0));
    }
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
    code.push(Instruction::I32Load(guest(access.tag(), 2)));
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I32Const((!IN_PAGE).cast_signed()));
    code.push(Instruction::I32And);
    code.push(Instruction::I32Ne);
    code.push(Instruction::BrIf(0));
    base(code, bases, abi::REGION_BASE);
    code.push(Instruction::LocalGet(addr));
    code.push(Instruction::I32Add);
    code.push(Instruction::LocalGet(entry));
    code.push(Instruction::I32Load(guest(ADDEND, 2)));
    code.push(Instruction::I32Add);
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
        // 領域の中の番地を作業用の局所変数 (表の項目の番地はもう要らない) に置き、8 バイトずつ受け渡しの領域へ写す。
        Access::LoadWide(span) => {
            code.push(Instruction::LocalSet(entry));
            for at in (0..span.bytes()).step_by(8) {
                code.push(Instruction::I32Const(0));
                code.push(Instruction::LocalGet(entry));
                code.push(Instruction::I64Load(guest(at, 0)));
                code.push(Instruction::I64Store(at_scratch(at)));
            }
        }
        Access::LoadLow(low) => code.push(low.reading(guest(0, 0))),
        Access::StoreLow(low, value) => {
            code.push(Instruction::LocalGet(value));
            code.push(low.writing(guest(0, 0)));
        }
        Access::StoreWide(span, Wide::Lanes(lanes)) => {
            code.push(Instruction::LocalSet(entry));
            for (at, lane) in (0..u32::from(span.lanes())).zip(lanes) {
                code.push(Instruction::LocalGet(entry));
                code.push(Instruction::LocalGet(lane));
                code.push(Instruction::I32Store(guest(at.saturating_mul(4), 0)));
            }
        }
        Access::StoreWide(span, Wide::Halves(halves)) => {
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
///
/// # 契約
/// - 後: 状態の記憶の SCRATCH + `offset` への 8 バイトの揃えの即値
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32) -> MemArg)]
pub(crate) fn at_scratch(offset: u32) -> MemArg {
    at(abi::SCRATCH.saturating_add(offset), 3)
}

/// 遅い経路の後: `$done` を閉じる。
///
/// # 契約
/// - 前: open の後に遅い経路を書いた @caller
/// - 後: 遅い経路の後で `$done` を閉じる
/// - 変える: code.bytes, code.depth
pub(crate) fn close(code: &mut Body) {
    code.push(Instruction::End);
}
