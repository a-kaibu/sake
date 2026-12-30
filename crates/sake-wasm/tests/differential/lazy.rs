//! 遅延したフラグ: つなぎの module の `flags` 関数と状態の記憶の `decode` が、どの演算でも
//! [`sake_ssa::ir::LazyOp::apply`] (参照実行器の alu) と同じ EFLAGS を作る。

use sake_isa::Operands;
use proptest::prelude::*;
use sake_ssa::ir::LazyOp;
use wasmi::{Engine, Linker, Memory, MemoryType, Module, Ref, RefType, Store, Table, TableType, TypedFunc};

/// `flags(op, a, b, prior) -> eflags`。
type Flags = TypedFunc<(i32, i32, i32, i32), i32>;

/// つなぎの module を作り、`flags(op, a, b, prior)` を返す。
fn flags_function() -> (Store<()>, Flags) {
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let memory = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
    let slots = sake_wasm::abi::LINK_SLOTS;
    let links = Table::new(&mut store, TableType::new(RefType::Func, slots, Some(slots)), Ref::Func(wasmi::Nullable::Null)).unwrap();
    let mut linker = Linker::new(&engine);
    linker.define("env", "state", memory).unwrap();
    linker.define("env", "guest", Memory::new(&mut store, MemoryType::new(1, None)).unwrap()).unwrap();
    linker.define("env", "links", links).unwrap();
    linker.define("env", "blocks", Table::new(&mut store, TableType::new(RefType::Func, 0, None), Ref::Func(wasmi::Nullable::Null)).unwrap()).unwrap();
    let module = Module::new(&engine, sake_wasm::chain::module()).unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let flags = instance.get_typed_func::<(i32, i32, i32, i32), i32>(&store, sake_wasm::chain::FLAGS_EXPORT).unwrap();
    (store, flags)
}

/// 境目の値 (0・符号・桁あふれ・幅の境目) と、その組み合わせ。
const EDGES: [u32; 12] = [0, 1, 2, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF];

/// SHL/SHR/SAR の packed-state helper は元の語全域を受け、回数をマスクしてから旗を求める。
#[test]
fn the_flags_function_accepts_raw_shift_operands_and_counts() {
    use sake_ssa::ir::LazyKind;
    let (mut store, flags) = flags_function();
    for op in LazyOp::ALL.into_iter().filter(|op| matches!(op.kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar)) {
        for a in [0u32, 0x81, 0x100, 0x8000_0081, u32::MAX] {
            for b in [0u32, 1, 8, 16, 31, 32, 33, 64, u32::MAX] {
                for prior in PRIORS {
                    let got = flags.call(&mut store, (op.code().cast_signed(), a.cast_signed(), b.cast_signed(), prior.cast_signed())).unwrap();
                    assert_eq!(got.cast_unsigned(), op.apply(Operands { a, b }, prior), "{op:?} {a:#x} {b:#x} {prior:#x}");
                }
            }
        }
    }
}

/// 前の EFLAGS の例: 全て 0、全て 1、状態フラグだけ、状態フラグ以外。
const PRIORS: [u32; 4] = [0, 0xFFFF_FFFF, sake_cpu::Flags::STATUS, !sake_cpu::Flags::STATUS];

#[test]
fn the_flags_function_matches_lazy_apply_for_every_op() {
    let (mut store, flags) = flags_function();
    for op in LazyOp::ALL {
        for (a, b, prior) in EDGES.iter().flat_map(|&a| EDGES.iter().flat_map(move |&b| PRIORS.map(|prior| (a, b, prior)))) {
            // シフトは回数が 1 から 31 で引数が幅に収まるのが契約 (0 ならフラグを変えないので遅延の形にならない)。
            let shift = matches!(op.kind, sake_ssa::ir::LazyKind::Shl | sake_ssa::ir::LazyKind::Shr | sake_ssa::ir::LazyKind::Sar);
            let b = if shift { (b % 31).wrapping_add(1) } else { b };
            let a = if shift { a & op.width.mask() } else { a };
            let got = flags.call(&mut store, (op.code().cast_signed(), a.cast_signed(), b.cast_signed(), prior.cast_signed())).unwrap();
            assert_eq!(got.cast_unsigned(), op.apply(Operands { a, b }, prior), "{op:?} {a:#x} {b:#x} {prior:#x}");
        }
    }
    // 0 (遅延していない) と知らない番号は前の EFLAGS のまま。
    for code in [0u32, 49, 50, 0xFFFF_FFFF] {
        for prior in PRIORS {
            assert_eq!(flags.call(&mut store, (code.cast_signed(), 1, 2, prior.cast_signed())).unwrap().cast_unsigned(), prior, "{code}");
        }
    }
}

#[test]
fn every_lazy_formula_fits_the_flags_locals() {
    for op in LazyOp::ALL {
        let formula = sake_wasm::chain::formula(op).unwrap();
        assert!(formula.block.nodes.iter().all(|node| !matches!(node, sake_ssa::ir::Node::Load(_) | sake_ssa::ir::Node::Wide(..))), "{op:?}: 記憶を読むか割る");
        let used = formula.slots.iter().flatten().count();
        assert!(u32::try_from(used).unwrap() <= sake_wasm::chain::FLAGS_MAX_VALUES, "{op:?} {used}");
        // 番号は 0 から隙間なく振る。
        let mut slots: Vec<u32> = formula.slots.iter().flatten().copied().collect();
        slots.sort_unstable();
        assert_eq!(slots, (0..u32::try_from(used).unwrap()).collect::<Vec<_>>(), "{op:?}");
    }
}

proptest! {
    #[test]
    fn the_flags_function_matches_lazy_apply_on_random_values(index in 0usize..48, a: u32, b: u32, prior: u32) {
        let (mut store, flags) = flags_function();
        let op = LazyOp::ALL[index];
        // シフトは回数が 1 から 31 で引数が幅に収まるのが契約 (0 ならフラグを変えないので遅延の形にならない)。
        let shift = matches!(op.kind, sake_ssa::ir::LazyKind::Shl | sake_ssa::ir::LazyKind::Shr | sake_ssa::ir::LazyKind::Sar);
        let b = if shift { (b % 31).wrapping_add(1) } else { b };
        let a = if shift { a & op.width.mask() } else { a };
        let got = flags.call(&mut store, (op.code().cast_signed(), a.cast_signed(), b.cast_signed(), prior.cast_signed())).unwrap();
        prop_assert_eq!(got.cast_unsigned(), op.apply(Operands { a, b }, prior));
    }

    #[test]
    fn lazy_flags_in_the_state_decode_to_the_reference_flags(index in 0usize..49, a: u32, b: u32, prior: u32) {
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        cpu.flags = sake_cpu::Flags::from_bits(prior);
        let mut bytes = sake_wasm::abi::encode(&cpu, sake_wasm::abi::Bases { tlb: 0, region: 0 });
        let code = u32::try_from(index).unwrap();
        for (offset, value) in [(sake_wasm::abi::LAZY_OP, code), (sake_wasm::abi::LAZY_A, a), (sake_wasm::abi::LAZY_B, b)] {
            let start = usize::try_from(offset).unwrap();
            bytes[start..][..4].copy_from_slice(&value.to_le_bytes());
        }
        let mut decoded = sake_cpu::Cpu::new(0);
        sake_wasm::abi::decode(&bytes, &mut decoded).unwrap();
        let expected = LazyOp::from_code(code).map_or(cpu.flags.bits(), |op| op.apply(Operands { a, b }, cpu.flags.bits()));
        prop_assert_eq!(decoded.flags.bits(), expected);
        // 知らない番号は読めない状態として拒む。
        bytes[usize::try_from(sake_wasm::abi::LAZY_OP).unwrap()..][..4].copy_from_slice(&49u32.to_le_bytes());
        prop_assert!(sake_wasm::abi::decode(&bytes, &mut decoded).is_none());
    }

    /// SIMD の部分は MXCSR と XMM を書き、戻すと XMM だけが戻る (MXCSR は戻さない)。整数の部分は XMM に触れない。
    #[test]
    fn xmm_crosses_the_state_only_when_simd_is_synced(lanes: [u128; 8], kept: [u128; 8]) {
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        cpu.sse.xmm = lanes;
        let simd = sake_wasm::abi::encode_simd(&cpu);
        prop_assert_eq!(&simd[..4], &cpu.sse.mxcsr().to_le_bytes());
        let integer = sake_wasm::abi::encode(&cpu, sake_wasm::abi::Bases { tlb: 0, region: 0 });
        let mut decoded = sake_cpu::Cpu::new(0);
        decoded.sse.xmm = kept;
        sake_wasm::abi::decode(&integer, &mut decoded).unwrap();
        prop_assert_eq!(decoded.sse.xmm, kept);
        decoded.sse.set_mxcsr(0x1F81).unwrap();
        sake_wasm::abi::decode_simd(&simd, &mut decoded).unwrap();
        prop_assert_eq!(decoded.sse.xmm, lanes);
        prop_assert_eq!(decoded.sse.mxcsr(), 0x1F81);
        prop_assert!(sake_wasm::abi::decode_simd(&simd[..sake_wasm::abi::SIMD_LEN - 1], &mut decoded).is_none());
    }

    /// 倍精度の値から作った 80 ビットの値は、0 か正規化数なら同じ倍精度で置き (符号・指数の 2 バイトは読まない)、
    /// 非正規化数・無限大・NaN は 80 ビットの形で置く。どちらも戻すと同じ値。
    #[test]
    fn x87_registers_that_fit_a_double_are_kept_as_doubles(raw: [(u64, u8); 8], garbage: u16) {
        // 四つに一つは指数の欄を 0 (0 か非正規化数)、四つに一つは全て 1 (無限大か NaN) にする。
        let doubles = raw.map(|(bits, kind)| match kind % 4 {
            0 => bits & !(0x7FF << 52),
            1 => bits | (0x7FF << 52),
            _ => bits,
        });
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        let mut parts = cpu.fpu.parts();
        parts.regs = doubles.map(|bits| sake_cpu::f80::F80::from_f64_bits(bits).value);
        cpu.fpu.set_parts(parts);
        let mut bytes = sake_wasm::abi::encode_x87(&cpu);
        let at = |offset: u32| usize::try_from(offset.checked_sub(sake_wasm::abi::X87).unwrap()).unwrap();
        let marks = u32::from_le_bytes(bytes[at(sake_wasm::abi::X87_F64)..][..4].try_into().unwrap());
        for ((index, bits), slot) in (0u32..).zip(doubles).zip(bytes.as_chunks_mut::<16>().0) {
            let field = bits >> 52 & 0x7FF;
            let kept = (1..=0x7FE).contains(&field) || bits << 1 == 0;
            prop_assert_eq!(marks >> index & 1 == 1, kept);
            if kept {
                prop_assert_eq!(u64::from_le_bytes(slot[..8].try_into().unwrap()), bits);
                slot[8..10].copy_from_slice(&garbage.to_le_bytes());
            }
        }
        let mut decoded = sake_cpu::Cpu::new(0);
        sake_wasm::abi::decode_x87(&bytes, &mut decoded).unwrap();
        prop_assert_eq!(decoded.fpu.parts(), cpu.fpu.parts());
    }

    /// x87 の部分は物理的なレジスタ・TOP・空きの印・状態語・制御語・FIP を書き、戻すと同じ状態になる (FOP・FDP は戻す先のまま)。
    /// 遅延した C1 (番号と二つの値) があれば、戻すときに参照実行器の丸めで状態語の C1 を作り、知らない番号は拒む。
    #[test]
    fn x87_state_round_trips_through_the_state_memory(regs: [(u64, u16); 8], empty: u8, top: u8, status: u16, control: u16, ip: u32, code in 0u32..12, a: u64, b: u64) {
        let mut cpu = sake_cpu::Cpu::new(super::harness::CODE);
        let mut parts = cpu.fpu.parts();
        parts.regs = regs.map(|(significand, sign_exponent)| sake_cpu::f80::F80 { significand, sign_exponent });
        parts.empty = empty;
        parts.top = top;
        parts.status = status;
        parts.control = control;
        parts.last_ip = ip;
        cpu.fpu.set_parts(parts);
        let mut bytes = sake_wasm::abi::encode_x87(&cpu);
        let mut decoded = sake_cpu::Cpu::new(0);
        sake_wasm::abi::decode_x87(&bytes, &mut decoded).unwrap();
        prop_assert_eq!(decoded.fpu.parts(), cpu.fpu.parts());
        let at = |offset: u32| usize::try_from(offset.checked_sub(sake_wasm::abi::X87).unwrap()).unwrap();
        // 倍精度に正確に収まる値 (0 か倍精度の正規化数) だけを倍精度で置き、その倍精度は同じ値。
        let doubles = u32::from_le_bytes(bytes[at(sake_wasm::abi::X87_F64)..][..4].try_into().unwrap());
        for (index, value) in (0u32..).zip(parts.regs) {
            let exact = value.to_f64_bits(sake_cpu::f80::Rounding::Nearest);
            let field = exact.0 >> 52 & 0x7FF;
            let zero = value.exponent() == 0 && value.significand == 0;
            let fits = exact.1.bits() == 0 && sake_cpu::f80::F80::from_f64_bits(exact.0).value == value && (zero || (1..=0x7FE).contains(&field));
            prop_assert_eq!(doubles >> index & 1 == 1, fits);
            prop_assert_eq!(sake_wasm::abi::exact_f64(value), fits.then_some(exact.0));
        }
        prop_assert_eq!(doubles >> 8, 0);
        bytes[at(sake_wasm::abi::X87_C1)..][..4].copy_from_slice(&code.to_le_bytes());
        bytes[at(sake_wasm::abi::X87_C1_A)..][..8].copy_from_slice(&a.to_le_bytes());
        bytes[at(sake_wasm::abi::X87_C1_B)..][..8].copy_from_slice(&b.to_le_bytes());
        match (code, sake_cpu::fpu::LazyC1::from_code(code)) {
            (0, _) => {
                sake_wasm::abi::decode_x87(&bytes, &mut decoded).unwrap();
                prop_assert_eq!(decoded.fpu.parts(), cpu.fpu.parts());
            }
            (_, Some(lazy)) => {
                sake_wasm::abi::decode_x87(&bytes, &mut decoded).unwrap();
                let c1 = if lazy.up(Operands { a, b }) { sake_cpu::fpu::C1 } else { 0 };
                prop_assert_eq!(decoded.fpu.parts().status, (cpu.fpu.parts().status & !sake_cpu::fpu::C1) | c1);
            }
            (_, None) => prop_assert!(sake_wasm::abi::decode_x87(&bytes, &mut decoded).is_none()),
        }
        prop_assert!(sake_wasm::abi::decode_x87(&bytes[..sake_wasm::abi::X87_LEN.checked_sub(1).unwrap()], &mut decoded).is_none());
    }
}

/// ビルドのときに build.rs が作って組み込んだ `flags` の本体は、製品の src/flags.rs が作る本体と同じ (build.rs が
/// 古いファイルや別の式から作っていない)。
#[test]
fn the_built_flags_body_is_what_the_flags_source_makes() {
    assert_eq!(sake_wasm::chain::flags_function().into_raw_body(), sake_wasm::chain::FLAGS_BODY);
}
