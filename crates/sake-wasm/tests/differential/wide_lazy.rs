//! 64 ビットの受け口の `compute`: 遅延した x86-64 のフラグは、どの演算でも [`sake_ssa::ir::LazyOp::apply`] (参照
//! 実行器の alu) と同じ値になり、他の番号はホストに渡る。

use proptest::prelude::*;
use sake_isa::Operands;
use sake_ssa::isa::LazyFlags as _;
use wasmi::{Engine, Func, Linker, Memory, MemoryType, Module, Store, TypedFunc};

/// `compute(code, a, b, c)`。
type Compute = TypedFunc<(i32, i64, i64, i64), i64>;

/// ホストの `jit_wide_compute` が返す印。
fn host_mark(code: i32, a: i64) -> i64 {
    a.wrapping_mul(31).wrapping_add(i64::from(code))
}

/// 受け口の module を作り、`compute` を返す。
fn compute_function() -> (Store<()>, Compute) {
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let mut linker = Linker::new(&engine);
    linker.define("env", "state", Memory::new(&mut store, MemoryType::new(sake_wasm::abi::STATE_PAGES, None)).unwrap()).unwrap();
    linker.define("env", "guest", Memory::new(&mut store, MemoryType::new(1, None)).unwrap()).unwrap();
    let memory = Func::wrap(&mut store, |_: i32, _: i64, _: i32, _: i64| 0i32);
    let compute = Func::wrap(&mut store, |code: i32, a: i64, _: i64, _: i64| host_mark(code, a));
    linker.define("sake", "jit_wide_memory", memory).unwrap();
    linker.define("sake", "jit_wide_compute", compute).unwrap();
    let module = Module::new(&engine, sake_wasm::wide::adapter::module(0)).unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let compute = instance.get_typed_func::<(i32, i64, i64, i64), i64>(&store, "compute").unwrap();
    (store, compute)
}

/// 番号 `code` の遅延した演算を `compute` と参照実行器の両方で作って照らす。
fn check(store: &mut Store<()>, compute: Compute, code: u32, a: u64, b: u64, prior: u32) {
    let op = <sake_ssa::ir::LazyOp<sake_x64::Width>>::from_code(code).unwrap();
    // シフトの回数は 0 でないのが契約 (0 ならフラグを変えないので遅延の形にならない)。
    let shift = matches!(op.kind, sake_ssa::ir::LazyKind::Shl | sake_ssa::ir::LazyKind::Shr | sake_ssa::ir::LazyKind::Sar);
    let most = if op.width == sake_x64::Width::W64 { 63 } else { 31 };
    let b = if shift { b.checked_rem(most).unwrap().wrapping_add(1) } else { b };
    let far = sake_wasm::wide::Far::Flags(code).code();
    let got = compute.call(store, (far.cast_signed(), a.cast_signed(), b.cast_signed(), i64::from(prior))).unwrap();
    assert_eq!(got.cast_unsigned(), u64::from(op.apply(Operands { a, b }, prior)), "{op:?} {a:#x} {b:#x} {prior:#x}");
}

/// 境目の値 (0・符号・桁あふれ・幅の境目)。
const EDGES: [u64; 14] = [0, 1, 2, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x7FFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000];

/// 前の RFLAGS の例: 全て 0、全て 1、状態フラグだけ、状態フラグ以外。
const PRIORS: [u32; 4] = [0, 0xFFFF_FFFF, sake_cpu::Flags::STATUS, !sake_cpu::Flags::STATUS];

/// x86-64 の遅延した演算の番号の全て。
fn codes() -> impl Iterator<Item = u32> {
    (1..=sake_wasm::wide::flags::OPS).filter(|code| <sake_ssa::ir::LazyOp<sake_x64::Width>>::from_code(*code).is_some())
}

#[test]
fn the_wide_flags_function_matches_lazy_apply_for_every_op() {
    let (mut store, compute) = compute_function();
    assert_eq!(codes().count(), 64);
    for code in codes() {
        for (a, b, prior) in EDGES.iter().flat_map(|&a| EDGES.iter().flat_map(move |&b| PRIORS.map(|prior| (a, b, prior)))) {
            check(&mut store, compute, code, a, b, prior);
        }
    }
}

#[test]
fn numbers_that_are_not_flags_reach_the_host() {
    let (mut store, compute) = compute_function();
    let after = sake_wasm::wide::Far::Flags(sake_wasm::wide::flags::OPS).code().wrapping_add(1);
    for code in (0..=sake_wasm::wide::flags::FLAGS_BASE).chain([after, u32::MAX]) {
        let code = code.cast_signed();
        assert_eq!(compute.call(&mut store, (code, 5, 6, 7)).unwrap(), host_mark(code, 5), "{code}");
    }
}

proptest! {
    #[test]
    fn the_wide_flags_function_matches_lazy_apply_on_random_operands(code in 1u32..=64, a in any::<u64>(), b in any::<u64>(), prior in any::<u32>()) {
        let (mut store, compute) = compute_function();
        check(&mut store, compute, code, a, b, prior);
    }
}
