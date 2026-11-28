//! 受け口の module (sake_wasm::adapter) の差分試験: wasmi の上で、受け口の export を任意の
//! 引数で呼び、演算は sake_wasm::helpers::call と、メモリのアクセスはメモリに直に読み書きした
//! 結果と一致することを確かめる。約束に合わない呼び出しなら受け口は trap する。

#[cfg(test)]
mod adapter {
    use proptest::prelude::*;
    use sake_cpu::exec::{Bus, MemFault};
    use sake_wasm::abi::{Import, RUNNING, Running, SCRATCH, Span, Stored, Watch};
    use sake_wasm::dispatch::{Backing, Generation, Space};
    use sake_wasm::adapter;
    use sake_wasm::helpers;
    use wasmi::{Caller, Engine, Instance, Linker, Memory, MemoryType, Module, Store, Val};

    /// ゲストのメモリの大きさ。これより先に掛かるアクセスは失敗する。
    const RAM: u32 = 0x100;
    /// 実行中のブロックの命令とする範囲。
    const CODE: Span = Span { start: 0x80, bytes: 0x10 };
    const SCRATCH_AT: usize = 64;
    const _: () = assert!(SCRATCH == 64);

    #[derive(Default)]
    struct Data {
        ram: Vec<u8>,
        state: Option<Memory>,
        /// 長さが 1・2・4 でない読み書きの数 (load_block・store_block)。
        blocks: u32,
        /// jit_packed の答え (Node のホストと同じもの)。
        packer: adapter::Packer,
        /// jit_store が受けた、書いたブロックの先頭 (状態の記憶の RUNNING)。
        running: Vec<i32>,
    }

    fn range(addr: i32, len: i32) -> Option<core::ops::Range<usize>> {
        let start = usize::try_from(addr.cast_unsigned()).ok()?;
        let end = start.checked_add(usize::try_from(len).ok()?)?;
        (end <= usize::try_from(RAM).ok()?).then_some(start..end)
    }

    fn stored(ok: bool, addr: i32, len: i32) -> i32 {
        let written: Result<(), ()> = if ok { Ok(()) } else { Err(()) };
        let watch = Watch::new(&[(0, Generation::default())]).unwrap();
        Stored::of(&written, addr.cast_unsigned(), len.cast_unsigned(), Running { span: CODE, watch }, &Unchanged).number()
    }

    /// 世代が変わらないメモリ (この試験は実行中のブロックの範囲だけを確かめる)。
    struct Unchanged;

    impl Bus for Unchanged {
        fn load(&mut self, _: u32, _: &mut [u8]) -> Result<(), MemFault> {
            Ok(())
        }

        fn fetch(&mut self, _: u32, _: &mut [u8]) -> Result<(), MemFault> {
            Ok(())
        }

        fn store(&mut self, _: u32, _: &[u8]) -> Result<(), MemFault> {
            Ok(())
        }
    }

    impl Backing for Unchanged {
        fn generation(&self, _: u32) -> Generation {
            Generation::default()
        }

        fn space(&self) -> Space {
            Space(0, 0)
        }

        fn watch(&mut self, _: u32) {}

        fn unwatch(&mut self) {}

        fn watched_writes(&self) -> u64 {
            0
        }

        /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
        fn fast(&self) -> Option<sake_wasm::dispatch::Fast<'_>> {
            None
        }

        fn missed(&mut self, _: u32, _: bool) {
            // 表が無いので載せる所が無い。
        }

        /// 表が無いので、どの頁も速い経路で書かれない。
        fn protect_code(&mut self, _: u32) -> bool {
            true
        }

        fn release_code(&mut self) {
            // 保護している頁が無い。
        }
    }

    fn window(len: usize) -> core::ops::Range<usize> {
        SCRATCH_AT..SCRATCH_AT.wrapping_add(len)
    }

    /// 状態の記憶の受け渡しの領域 `len` バイト。
    fn scratch(caller: &Caller<'_, Data>, len: usize) -> Vec<u8> {
        let state = caller.data().state.unwrap();
        state.data(caller)[window(len)].to_vec()
    }

    fn put_scratch(caller: &mut Caller<'_, Data>, bytes: &[u8]) {
        let state = caller.data().state.unwrap();
        state.data_mut(caller)[window(bytes.len())].copy_from_slice(bytes);
    }

    fn instance() -> (Store<Data>, Instance, Memory) {
        let engine = Engine::default();
        let mut store = Store::new(&engine, Data { ram: vec![0; 0x100], ..Data::default() });
        let memory = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
        store.data_mut().state = Some(memory);
        let mut linker = Linker::<Data>::new(&engine);
        linker.define("env", "state", memory).unwrap();
        linker
            .func_wrap("sake", "jit_packed", |mut caller: Caller<'_, Data>, index: i32, word: i32, a: i32, b: i32, c: i32, d: i32, e: i32| -> i64 {
                caller.data_mut().packer.packed(index.cast_unsigned(), word.cast_unsigned(), [a, b, c, d, e])
            })
            .unwrap();
        linker
            .func_wrap("sake", "jit_load", |caller: Caller<'_, Data>, addr: i32, len: i32| -> i64 {
                if ![1, 2, 4].contains(&len) {
                    return -1;
                }
                match range(addr, len) {
                    None => 1 << 32,
                    Some(at) => {
                        let mut word = [0u8; 4];
                        word[..at.len()].copy_from_slice(&caller.data().ram[at]);
                        i64::from(u32::from_le_bytes(word))
                    }
                }
            })
            .unwrap();
        linker
            .func_wrap("sake", "jit_store", |mut caller: Caller<'_, Data>, addr: i32, len: i32, value: i32, running: i32| -> i32 {
                if ![1, 2, 4].contains(&len) {
                    return -1;
                }
                caller.data_mut().running.push(running);
                let at = range(addr, len);
                if let Some(at) = at.clone() {
                    let bytes = value.to_le_bytes();
                    let size = at.len();
                    caller.data_mut().ram[at].copy_from_slice(&bytes[..size]);
                }
                stored(at.is_some(), addr, len)
            })
            .unwrap();
        linker
            .func_wrap("env", "load_block", |mut caller: Caller<'_, Data>, addr: i32, len: i32| -> i32 {
                caller.data_mut().blocks = caller.data().blocks.wrapping_add(1);
                if !(0..=32).contains(&len) {
                    return -1;
                }
                match range(addr, len) {
                    None => 1,
                    Some(at) => {
                        let bytes = caller.data().ram[at].to_vec();
                        put_scratch(&mut caller, &bytes);
                        0
                    }
                }
            })
            .unwrap();
        linker
            .func_wrap("env", "store_block", |mut caller: Caller<'_, Data>, addr: i32, len: i32| -> i32 {
                caller.data_mut().blocks = caller.data().blocks.wrapping_add(1);
                if !(0..=32).contains(&len) {
                    return -1;
                }
                let at = range(addr, len);
                if let Some(at) = at.clone() {
                    let bytes = scratch(&caller, at.len());
                    caller.data_mut().ram[at].copy_from_slice(&bytes);
                }
                stored(at.is_some(), addr, len)
            })
            .unwrap();
        let bytes = adapter::module();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let module = Module::new(&engine, &bytes).unwrap();
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        (store, instance, memory)
    }

    /// 受け口の `import` を呼ぶ。trap したら None。
    fn call(store: &mut Store<Data>, instance: &Instance, import: Import, args: &[i32]) -> Option<Vec<i32>> {
        let func = instance.get_func(&*store, import.name()).unwrap();
        let (_, results) = import.arity();
        let params: Vec<Val> = args.iter().map(|arg| Val::I32(*arg)).collect();
        let mut out = vec![Val::I32(0); usize::from(results)];
        func.call(&mut *store, &params, &mut out).ok()?;
        Some(out.iter().map(|value| value.i32().unwrap()).collect())
    }

    /// 番号の引数になりやすい値と、任意の値。
    fn arg() -> impl Strategy<Value = i32> {
        prop_oneof![
            prop::sample::select(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 15, 16, 31, 32, 33, -1]),
            any::<i32>(),
        ]
    }

    #[test]
    fn exports_every_import_with_its_type() {
        let (store, instance, _) = instance();
        for import in Import::ALL {
            let func = instance.get_func(&store, import.name()).unwrap();
            let ty = func.ty(&store);
            let (params, results) = import.arity();
            assert_eq!(ty.params().len(), usize::from(params), "{import:?}");
            assert_eq!(ty.results().len(), usize::from(results), "{import:?}");
        }
    }

    #[test]
    fn every_result_fits_its_field() {
        // 全ての幅・全ての演算で、端の値を詰められる (フラグは 12 ビットに収まる)。
        let edges = [0, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff, 0x7fff_ffff, -0x8000_0000, -1];
        for import in Import::ALL.into_iter().filter(|import| !adapter::fields(*import).is_empty()) {
            let (params, results) = import.arity();
            for width in [8, 16, 32] {
                for a in edges {
                    for b in edges {
                        let mut args = [width, a, b, 1, a];
                        if matches!(import, Import::Shift | Import::DoubleShift | Import::MulDiv | Import::BitScan) {
                            args = [1, width, a, b, a & 31];
                        }
                        let given = &args[..usize::from(params)];
                        let mut out = vec![0; usize::from(results)];
                        if helpers::call(import, given, &mut out).is_ok() {
                            for word in 0..2 {
                                let packed = adapter::packed(import.index(), word, args);
                                let wanted = adapter::fields(import).iter().any(|field| field.word == word);
                                assert_eq!(packed >= 0, wanted, "{import:?} {given:?} 語 {word}");
                            }
                        }
                    }
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

        #[test]
        fn arith_matches_helpers(which in 2usize..Import::ALL.len(), args in prop::array::uniform5(arg())) {
            let (mut store, instance, _) = instance();
            let import = Import::ALL[which];
            let (params, results) = import.arity();
            let given = &args[..usize::from(params)];
            let mut expected = vec![0; usize::from(results)];
            let wanted = helpers::call(import, given, &mut expected).ok().map(|()| expected);
            let got = call(&mut store, &instance, import, given);
            prop_assert_eq!(got, wanted, "{:?} {:?}", import, given);
        }

        /// 受け口を通した演算は、語がいくつでも (掛け算と割り算は二語) 一度だけ演算する。
        #[test]
        fn each_arith_call_through_the_adapter_computes_once(calls in prop::collection::vec((2usize..Import::ALL.len(), prop::array::uniform5(arg())), 1..40)) {
            let (mut store, instance, _) = instance();
            let mut previous = None;
            for (which, args) in &calls {
                let import = Import::ALL[*which];
                let params = usize::from(import.arity().0);
                let given = &args[..params];
                // 受け口は足りない引数を 0 にして渡す。
                let mut padded = [0i32; 5];
                padded[..params].copy_from_slice(given);
                let before = store.data().packer.computed();
                call(&mut store, &instance, import, given);
                let computed = store.data().packer.computed().wrapping_sub(before);
                let again = previous == Some((which, padded));
                prop_assert_eq!(computed, u64::from(!again), "{:?} {:?}", import, given);
                previous = Some((which, padded));
            }
        }

        /// 覚えた値を使う答えは、どんな順の呼び出しでも、毎回演算する答えと同じ。
        #[test]
        fn the_packer_answers_like_packed(calls in prop::collection::vec((0u32..20, 0u32..3, prop::array::uniform5(arg())), 1..60)) {
            let mut packer = adapter::Packer::default();
            for (index, word, args) in calls {
                prop_assert_eq!(packer.packed(index, word, args), adapter::packed(index, word, args), "{} {} {:?}", index, word, args);
                prop_assert_eq!(packer.packed(index, word, args), adapter::packed(index, word, args));
            }
        }

        #[test]
        fn memory_matches_ram(
            addr in prop_oneof![0i32..0x100, any::<i32>()],
            len in prop::sample::select(vec![0, 1, 2, 3, 4, 8, 16, 32, 33, -1]),
            ram in prop::collection::vec(any::<u8>(), 0x100),
            data in prop::array::uniform32(any::<u8>()),
            running in any::<i32>(),
        ) {
            let (mut store, instance, memory) = instance();
            store.data_mut().ram.clone_from(&ram);
            memory.data_mut(&mut store)[window(32)].copy_from_slice(&data);
            let running_at = usize::try_from(RUNNING).unwrap();
            memory.data_mut(&mut store)[running_at..running_at.wrapping_add(4)].copy_from_slice(&running.to_le_bytes());
            let fits = (0..=32).contains(&len);
            let at = range(addr, len);
            let status = call(&mut store, &instance, Import::Store, &[addr, len]);
            if !fits {
                prop_assert_eq!(status, None);
                return Ok(());
            }
            prop_assert_eq!(status, Some(vec![stored(at.is_some(), addr, len)]));
            let mut after = ram.clone();
            if let Some(at) = at.clone() {
                let size = at.len();
                after[at].copy_from_slice(&data[..size]);
            }
            prop_assert_eq!(&store.data().ram, &after);
            // 読み出し: 受け渡しの領域を消してから読み、長さの分だけが書かれる。
            memory.data_mut(&mut store)[window(32)].fill(0xee);
            let status = call(&mut store, &instance, Import::Load, &[addr, len]);
            prop_assert_eq!(status, Some(vec![i32::from(at.is_none())]));
            let mut wanted = [0xeeu8; 32];
            if let Some(at) = at {
                let size = at.len();
                wanted[..size].copy_from_slice(&after[at]);
            }
            prop_assert_eq!(&memory.data(&store)[window(32)], &wanted[..]);
            let word = [1, 2, 4].contains(&len);
            prop_assert_eq!(store.data().blocks, if word { 0 } else { 2 });
            // 1・2・4 バイトの書き込みは、状態の記憶の RUNNING (書いたブロック) を渡す。
            prop_assert_eq!(&store.data().running, &if word { vec![running] } else { Vec::new() });
        }
    }
}
