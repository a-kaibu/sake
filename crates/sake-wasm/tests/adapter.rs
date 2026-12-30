//! 受け口の module (sake_wasm::adapter) の差分試験: wasmi の上で、受け口の export を任意の
//! 引数で呼び、演算は sake_wasm::helpers::call と、メモリのアクセスはメモリに直に読み書きした
//! 結果と一致することを確かめる。約束に合わない呼び出しなら受け口は trap する。

#[cfg(test)]
#[path = "adapter/host.rs"]
mod host;

#[cfg(test)]
mod adapter {
    use crate::host::{range, stored, window, instance, call, arg};
    use proptest::prelude::*;
    use sake_wasm::abi::{Import, RUNNING};
    use sake_wasm::adapter;
    use sake_wasm::float;
    use sake_wasm::helpers;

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
            let float::Answer { value, meta } = float::answer(float::Asked { op, control }, [a, b]);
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
            len in prop::sample::select(vec![0, 1, 2, 3, 4, 8, 10, 16, 31, 32, 33, -1]),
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
                prop_assert_eq!(call(&mut store, instance, Import::Load, &[addr, len]), None);
                prop_assert_eq!(store.data().blocks, 0);
                prop_assert_eq!(&memory.data(&store)[window(32)], &data);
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
            // 全ての長さの書き込みで状態の記憶の RUNNING (書いたブロック) を渡す。
            prop_assert_eq!(&store.data().running, &[running]);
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
            assert_eq!(trap_from(trap_code(trap)), Some(trap), "{trap:?}");
        }
    }
}
