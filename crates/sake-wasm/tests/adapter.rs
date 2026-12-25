//! 受け口の module (sake_wasm::adapter) の差分試験: wasmi の上で、受け口の export を任意の
//! 引数で呼び、演算は sake_wasm::helpers::call と、メモリのアクセスはメモリに直に読み書きした
//! 結果と一致することを確かめる。約束に合わない呼び出しなら受け口は trap する。

#[cfg(test)]
mod adapter {
    use proptest::prelude::*;
    use sake_cpu::exec::{Bus, MemFault};
    use sake_wasm::abi::{Import, RUNNING, Running, SCRATCH, Span, Stored, Watch};
    use sake_guestmem::backing::Backing;
use sake_guestmem::backing::Generation;
use sake_guestmem::backing::Space;
use sake_guestmem::backing::Stamp;
    use sake_wasm::adapter;
    use sake_wasm::float;
    use sake_wasm::helpers;
    use wasmi::{Caller, Engine, FuncType, Instance, Linker, Memory, MemoryType, Module, Store, Val, ValType};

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
        /// 演算の口が演算した回数。
        computed: u64,
        /// 直前の演算の二語目 (jit_high の答え。Node のホストと同じもの)。
        high: i64,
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
        let watch = Watch::new(&[(sake_guestmem::Page::of(0), Generation::default())]).unwrap();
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
        fn generation(&self, _: sake_guestmem::Page) -> Generation {
            Generation::default()
        }

        fn mapping(&self, _: sake_guestmem::Page) -> sake_guestmem::backing::MapId {
            sake_guestmem::backing::MapId::default()
        }

        fn space(&self) -> Space {
            Space(0, 0)
        }

        /// 印を持たない (統括はいつも頁の世代を数え直す)。
        fn stamp(&self) -> Option<Stamp> {
            None
        }

        fn watch(&mut self, _: sake_guestmem::Page) {}

        fn unwatch(&mut self) {}

        fn watch_epoch(&self) -> u64 {
            0
        }

        /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
        fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
            None
        }

        fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
            // 表が無いので載せる所が無い。
            sake_guestmem::backing::Filled::Any
        }

        /// 表が無いので、どの頁も速い経路で書かれない。
        fn protect_code(&mut self, _: sake_guestmem::Page) -> bool {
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
        for import in adapter::ARITH {
            let (params, _) = import.arity();
            let ty = FuncType::new(vec![ValType::I32; usize::from(params)], [ValType::I64]);
            linker
                .func_new("sake", &adapter::host_name(import), ty, move |mut caller: Caller<'_, Data>, args: &[Val], out: &mut [Val]| {
                    let args: Vec<i32> = args.iter().map(|arg| arg.i32().unwrap()).collect();
                    let [low, high] = adapter::answer(import, &args);
                    caller.data_mut().computed = caller.data().computed.wrapping_add(1);
                    caller.data_mut().high = high;
                    out[0] = Val::I64(low);
                    Ok(())
                })
                .unwrap();
        }
        linker
            .func_wrap("sake", "jit_float", |mut caller: Caller<'_, Data>, op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32| -> i64 {
                let answer = float::answer([op, control], [(a, a_exponent), (b, b_exponent)]);
                caller.data_mut().computed = caller.data().computed.wrapping_add(1);
                caller.data_mut().high = i64::from(answer.meta);
                answer.value.cast_signed()
            })
            .unwrap();
        linker.func_wrap("sake", "jit_high", |caller: Caller<'_, Data>| -> i64 { caller.data().high }).unwrap();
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
    fn call(store: &mut Store<Data>, instance: Instance, import: Import, args: &[i32]) -> Option<Vec<i32>> {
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

    /// 受け口が import する演算の口は、Import::ALL からメモリのアクセスを除いた全てと同じ順。
    #[test]
    fn arith_lists_every_operation_in_order() {
        let operations: Vec<Import> = Import::ALL.into_iter().filter(|import| !matches!(import, Import::Load | Import::Store)).collect();
        assert_eq!(adapter::ARITH.to_vec(), operations);
        for import in operations {
            assert!(!adapter::fields(import).is_empty(), "{import:?}");
        }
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
                            let words = adapter::answer(import, given);
                            for (word, packed) in (0u32..).zip(words) {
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
            let got = call(&mut store, instance, import, given);
            prop_assert_eq!(got, wanted, "{:?} {:?}", import, given);
        }

        /// 受け口を通した演算は、語がいくつでも (掛け算と割り算は二語) 一度だけ演算する。
        #[test]
        fn each_arith_call_through_the_adapter_computes_once(calls in prop::collection::vec((2usize..Import::ALL.len(), prop::array::uniform5(arg())), 1..40)) {
            let (mut store, instance, _) = instance();
            for (which, args) in &calls {
                let import = Import::ALL[*which];
                let given = &args[..usize::from(import.arity().0)];
                let before = store.data().computed;
                call(&mut store, instance, import, given);
                prop_assert_eq!(store.data().computed.wrapping_sub(before), 1, "{:?} {:?}", import, given);
            }
        }

        /// 80 ビットの x87 の計算の口は、受け口を通しても同じ値と残り (不正確の他の例外の印の付いた負の値も) を、一度の計算で返す。
        #[test]
        fn float_through_the_adapter_matches(op in 0i32..24, control in any::<u16>(), a in any::<(i64, i32)>(), b in any::<(i64, i32)>()) {
            let (mut store, instance, _) = instance();
            let func = instance.get_typed_func::<(i32, i32, i64, i32, i64, i32), (i64, i32)>(&store, float::EXPORT).unwrap();
            let control = i32::from(control);
            let float::Answer { value, meta } = float::answer([op, control], [a, b]);
            let got = func.call(&mut store, (op, control, a.0, a.1, b.0, b.1)).unwrap();
            prop_assert_eq!(got, (value.cast_signed(), meta.cast_signed()));
            prop_assert_eq!(store.data().computed, 1);
        }

        /// 演算の口は、引数の数が演算の import と違えば答えない。
        #[test]
        fn answer_refuses_other_arities(which in 0usize..Import::ALL.len(), args in prop::collection::vec(arg(), 0..6)) {
            let import = Import::ALL[which];
            let fits = args.len() == usize::from(import.arity().0) && !adapter::fields(import).is_empty();
            if !fits {
                prop_assert_eq!(adapter::answer(import, &args), [-1, -1]);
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
            let status = call(&mut store, instance, Import::Store, &[addr, len]);
            if !fits {
                prop_assert_eq!(status, None);
                return Ok(());
            }
            prop_assert_eq!(status, Some(vec![stored(at.is_some(), addr, len)]));
            let mut after = ram;
            if let Some(at) = at.clone() {
                let size = at.len();
                after[at].copy_from_slice(&data[..size]);
            }
            prop_assert_eq!(&store.data().ram, &after);
            // 読み出し: 受け渡しの領域を消してから読み、長さの分だけが書かれる。
            memory.data_mut(&mut store)[window(32)].fill(0xee);
            let status = call(&mut store, instance, Import::Load, &[addr, len]);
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

    /// トラップは種類と付随の値へ書いて戻せる (#MF は待つ例外と SF の全ての組、割り込みは全ての番号)。
    #[test]
    fn every_trap_round_trips_through_its_code() {
        use sake_cpu::alu::DivideError;
        use sake_cpu::fpu::FloatPending;
        use sake_cpu::inst::Trap;
        use sake_wasm::abi::{trap_code, trap_from};
        let mut traps = vec![
            Trap::DivideError(DivideError::ByZero),
            Trap::DivideError(DivideError::Overflow),
            Trap::InvalidOpcode,
            Trap::Privileged,
            Trap::TooLong,
            Trap::Breakpoint,
            Trap::Overflow,
            Trap::SingleStep,
        ];
        traps.extend((0..=u8::MAX).map(Trap::Interrupt));
        traps.extend((0..0x80u8).map(|bits| Trap::FloatError(FloatPending::from_bits(bits))));
        for trap in traps {
            let (kind, value) = trap_code(trap);
            assert_eq!(trap_from(kind, value), Some(trap), "{trap:?}");
        }
    }
}
