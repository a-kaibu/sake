//! 一つの翻訳の出力を、生の状態の記憶と記録するつなぎの表の上で動かす部品。

use sake_isa::Operands;
use sake_wasm::abi::Code;
use sake_wasm::compiler::Compiler;

use super::CODE;

/// ブロックが移る先を記録するつなぎの表: どの欄も、渡された残りの実行量と状態の記憶の EIP を覚えて Next を返す関数で、
/// このファイルと round の試験が移る先の番地の欄には、その番地の印を置く。
fn recording_links(store: &mut wasmi::Store<(u32, Option<(i64, i32)>)>, state: wasmi::Memory) -> wasmi::Table {
    let record = wasmi::Func::wrap(&mut *store, move |mut cx: wasmi::Caller<'_, (u32, Option<(i64, i32)>)>, budget: i64| -> i32 {
        let at = usize::try_from(sake_wasm::abi::EIP).unwrap();
        let eip = i32::from_le_bytes(state.data(&cx)[at..][..4].try_into().unwrap());
        assert!(cx.data_mut().1.replace((budget, eip)).is_none());
        Code::Next.number()
    });
    for target in (CODE..CODE.strict_add(32)).chain([0, 1, u32::MAX]) {
        let at = usize::try_from(sake_wasm::abi::LINK_TAGS.strict_add(sake_wasm::abi::link_slot(target).strict_mul(4))).unwrap();
        state.data_mut(&mut *store)[at..][..4].copy_from_slice(&target.to_le_bytes());
    }
    let slots = sake_wasm::abi::LINK_SLOTS;
    wasmi::Table::new(store, wasmi::TableType::new(wasmi::RefType::Func, slots, Some(slots)), wasmi::Ref::Func(wasmi::Nullable::Val(record))).unwrap()
}

/// 生の状態の記憶を使う。連結先と遅い読み書きを記録して、誤った出口を参照実行が隠さないようにする。
pub(super) struct Raw {
    pub(super) store: wasmi::Store<(u32, Option<(i64, i32)>)>,
    pub(super) state: wasmi::Memory,
    pub(super) run: wasmi::TypedFunc<i64, i32>,
}

impl Raw {
    pub(super) fn new(bytes: &[u8], compact_exits: bool) -> Self {
        let engine = wasmi::Engine::default();
        let mut store = wasmi::Store::new(&engine, (0u32, None));
        let state = wasmi::Memory::new(&mut store, wasmi::MemoryType::new(sake_wasm::abi::STATE_PAGES, None)).unwrap();
        let guest = wasmi::Memory::new(&mut store, wasmi::MemoryType::new(1, None)).unwrap();
        for chunk in guest.data_mut(&mut store).as_chunks_mut::<4>().0.iter_mut().take(sake_guestmem::tlb::TLB_WORDS) {
            chunk.copy_from_slice(&sake_guestmem::tlb::TLB_NEVER.to_le_bytes());
        }
        let mut linker = wasmi::Linker::new(&engine);
        linker.define("env", "state", state).unwrap();
        linker.define("env", "guest", guest).unwrap();
        linker.func_wrap("env", "load", |mut cx: wasmi::Caller<'_, (u32, Option<(i64, i32)>)>, _: i32, _: i32| {
            cx.data_mut().0 = cx.data().0.saturating_add(1);
            1i32
        }).unwrap();
        linker.func_wrap("env", "store", |_: i32, _: i32| 1i32).unwrap();
        linker.define("env", "links", recording_links(&mut store, state)).unwrap();
        linker.func_wrap("env", "flags", |op: i32, a: i32, b: i32, prior: i32| {
            sake_ssa::ir::LazyOp::from_code(op.cast_unsigned()).unwrap().apply(Operands { a: a.cast_unsigned(), b: b.cast_unsigned() }, prior.cast_unsigned()).cast_signed()
        }).unwrap();
        let module = Compiler::default().with_compact_exits(compact_exits).compile(CODE, bytes, None).unwrap();
        let module = wasmi::Module::new(&engine, module.block.wasm).unwrap();
        let run = linker.instantiate_and_start(&mut store, &module).unwrap().get_typed_func(&store, "run").unwrap();
        Self { store, state, run }
    }

    pub(super) fn call(&mut self, budget: i64) -> i32 {
        self.run.call(&mut self.store, budget).unwrap()
    }

    pub(super) fn set(&mut self, offset: u32, bytes: &[u8]) {
        self.state.write(&mut self.store, usize::try_from(offset).unwrap(), bytes).unwrap();
    }

    pub(super) fn snapshot(&self) -> Vec<u8> {
        self.state.data(&self.store)[..sake_wasm::abi::STATE_LEN].to_vec()
    }
}
