//! 64 ビットのブロックを Wasm のホストから動かす二つの module の試験: つなぎの module の `call`・`warm` ([`sake_wasm::chain`]) と、
//! 受け口 ([`sake_wasm::wide::adapter`])。wasmi の上で、ホストの記憶と状態の記憶を別に作って動かす。

#[cfg(test)]
mod wide_host {
    use sake_ssa::arm64::Arm64;
    use sake_ssa::x64::X64;
    use sake_wasm::abi::{Code, LINK_SLOTS};
    use sake_wasm::chain::{self, MISSING};
    use sake_wasm::wide::abi::{LAZY_OP, NEXT, SCRATCH, SCRATCH_BYTES};
    use sake_wasm::wide::adapter;
    use sake_wasm::wide::dispatch::Arch;
    use wasmi::{Caller, Engine, Instance, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType};

    /// ホストの記憶の中の、状態の記憶と受け渡しの領域の位置。
    const STATE_AT: usize = 0x100;
    const HOST_AT: usize = 0x2001;
    /// 状態の記憶の前の内容。
    const STALE: u8 = 0xEE;

    /// 二つの記憶と、受け口が呼んだ引数の記録。
    struct World {
        store: Store<Vec<(i32, i64, i32, i64)>>,
        engine: Engine,
        state: Memory,
        guest: Memory,
    }

    fn world() -> World {
        let engine = Engine::default();
        let mut store = Store::new(&engine, Vec::new());
        let [state, guest] = [sake_wasm::abi::STATE_PAGES, 1].map(|pages| Memory::new(&mut store, MemoryType::new(pages, None)).unwrap());
        state.data_mut(&mut store).fill(STALE);
        World { store, engine, state, guest }
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|at| u8::try_from(at % 251).unwrap()).collect()
    }

    impl World {
        fn instantiate(&mut self, linker: &mut Linker<Vec<(i32, i64, i32, i64)>>, bytes: &[u8]) -> Instance {
            linker.define("env", "state", self.state).unwrap();
            linker.define("env", "guest", self.guest).unwrap();
            linker.instantiate_and_start(&mut self.store, &Module::new(&self.engine, bytes).unwrap()).unwrap()
        }

        fn read(&self, memory: Memory, at: usize, len: usize) -> Vec<u8> {
            memory.data(&self.store)[at..][..len].to_vec()
        }
    }

    /// 呼び口は、その CPU の状態の記憶をちょうど写してブロックを呼び、写し戻す。初回呼び出しは遅延したフラグを消して実行量 0 で
    /// 呼び、Short で返れば 1 を答える。欄が無ければ、どちらも MISSING。
    fn calls_with_the_state_of<I: Arch>() {
        let len = I::BLANK.as_ref().len();
        let mut world = world();
        world.guest.data_mut(&mut world.store)[STATE_AT..][..len].copy_from_slice(&pattern(len));
        let links = Table::new(&mut world.store, TableType::new(RefType::Func, LINK_SLOTS, Some(LINK_SLOTS)), Ref::Func(Nullable::Null)).unwrap();
        // 欄 0 は空、欄 1 は、入口の LAZY_OP の語を返り値に足すブロック (実行量 0 なら Short)。
        let blocks = Table::new(&mut world.store, TableType::new(RefType::Func, 2, None), Ref::Func(Nullable::Null)).unwrap();
        let state = world.state;
        let block = wasmi::Func::wrap(&mut world.store, move |mut caller: Caller<'_, _>, budget: i64| -> i32 {
            let at = usize::try_from(LAZY_OP).unwrap();
            let bytes = state.data_mut(&mut caller);
            let lazy = bytes[at..][..4] != [0; 4];
            bytes[0] = bytes[0].wrapping_add(1);
            if budget == 0 && !lazy { Code::Short.number() } else { i32::try_from(budget).unwrap().wrapping_add(1000) }
        });
        blocks.set(&mut world.store, 1, Ref::Func(Nullable::Val(block))).unwrap();
        let mut linker = Linker::new(&world.engine);
        linker.define("env", "links", links).unwrap();
        linker.define("env", "blocks", blocks).unwrap();
        let chain = world.instantiate(&mut linker, &chain::wide_module::<I>().unwrap());
        let call = chain.get_typed_func::<(i32, i32, i64), i32>(&world.store, chain::CALL_EXPORT).unwrap();
        let warm = chain.get_typed_func::<i32, i32>(&world.store, chain::WARM_EXPORT).unwrap();
        let at = i32::try_from(STATE_AT).unwrap();
        for missing in [0, 2] {
            assert_eq!((call.call(&mut world.store, (missing, at, 5)).unwrap(), warm.call(&mut world.store, missing).unwrap()), (MISSING, MISSING));
        }
        assert!(world.read(world.state, 0, len).iter().all(|byte| *byte == STALE));
        assert_eq!(warm.call(&mut world.store, 1).unwrap(), 1);
        assert_eq!(call.call(&mut world.store, (1, at, 5)).unwrap(), 1005);
        let mut expected = pattern(len);
        expected[0] = 1;
        assert_eq!((world.read(world.state, 0, len), world.read(world.guest, STATE_AT, len)), (expected.clone(), expected));
        assert_eq!((world.read(world.state, len, 1), world.read(world.guest, STATE_AT.wrapping_add(len), 1)), (vec![STALE], vec![0]));
        // 実行量 0 で Short 以外を返すブロックには 0。
        let ran = wasmi::Func::wrap(&mut world.store, |_: i64| -> i32 { Code::Next.number() });
        blocks.set(&mut world.store, 0, Ref::Func(Nullable::Val(ran))).unwrap();
        assert_eq!(warm.call(&mut world.store, 0).unwrap(), 0);
    }

    #[test]
    fn the_wide_module_calls_with_the_state_of_its_cpu() {
        assert_ne!(X64::BLANK.as_ref().len(), Arm64::BLANK.as_ref().len());
        calls_with_the_state_of::<X64>();
        calls_with_the_state_of::<Arm64>();
    }

    /// `status` を答えるホストに繋いだ受け口。読み出しは、ホストの領域を `value` にする。
    fn adapter(world: &mut World, status: i32, value: Vec<u8>) -> Instance {
        let guest = world.guest;
        let mut linker = Linker::new(&world.engine);
        linker.func_wrap("sake", "jit_wide_memory", move |mut caller: Caller<'_, Vec<(i32, i64, i32, i64)>>, load: i32, addr: i64, len: i32, running: i64| -> i32 {
            caller.data_mut().push((load, addr, len, running));
            if load != 0 {
                guest.data_mut(&mut caller)[HOST_AT..][..value.len()].copy_from_slice(&value);
            }
            status
        }).unwrap();
        linker.func_wrap("sake", "jit_wide_compute", |code: i32, a: i64, b: i64, c: i64| -> i64 { [(1, i64::from(code)), (2, a), (3, b), (5, c)].iter().map(|(weight, value): &(i64, i64)| weight.wrapping_mul(*value)).sum() }).unwrap();
        world.instantiate(&mut linker, &adapter::module(u32::try_from(HOST_AT).unwrap()))
    }

    #[test]
    fn the_wide_adapter_carries_values_both_ways() {
        let bytes = usize::try_from(SCRATCH_BYTES).unwrap();
        let scratch = usize::try_from(SCRATCH).unwrap();
        for (status, addr) in [(0, 0x1234_5678_9ABC_DEF0), (1, -8)] {
            let mut world = world();
            let running = 0x7FF0_1234_5678_i64;
            let next = usize::try_from(NEXT).unwrap();
            world.state.data_mut(&mut world.store)[next..][..8].copy_from_slice(&running.to_le_bytes());
            let adapter = adapter(&mut world, status, pattern(bytes));
            let [load, store] = ["load", "store"].map(|name| adapter.get_typed_func::<(i64, i32), i32>(&world.store, name).unwrap());
            assert_eq!(load.call(&mut world.store, (addr, 16)).unwrap(), status);
            assert_eq!(world.read(world.state, scratch, bytes), pattern(bytes));
            // 領域の外は書かない。
            assert_eq!(world.read(world.state, scratch.wrapping_add(bytes), 1), [STALE]);
            let written: Vec<u8> = pattern(bytes).into_iter().rev().collect();
            world.state.data_mut(&mut world.store)[scratch..][..bytes].copy_from_slice(&written);
            assert_eq!(store.call(&mut world.store, (addr, 32)).unwrap(), status);
            assert_eq!(world.read(world.guest, HOST_AT.wrapping_sub(1), bytes.wrapping_add(2)), [&[0][..], &written, &[0]].concat());
            assert_eq!(*world.store.data(), [(1, addr, 16, running), (0, addr, 32, running)]);
            let compute = adapter.get_typed_func::<(i32, i64, i64, i64), i64>(&world.store, "compute").unwrap();
            assert_eq!(compute.call(&mut world.store, (1, 10, 100, 1000)).unwrap(), 5321);
        }
    }

    #[test]
    fn the_wide_adapter_traps_on_a_refused_call() {
        let mut world = world();
        let adapter = adapter(&mut world, -1, Vec::new());
        for name in ["load", "store"] {
            let access = adapter.get_typed_func::<(i64, i32), i32>(&world.store, name).unwrap();
            assert!(access.call(&mut world.store, (0, 8)).is_err(), "{name}");
        }
    }
}
