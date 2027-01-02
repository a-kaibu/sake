//! 32 ビットの翻訳の保存 ([`Translator::keep`]) を読んだ統括は、同じ命令を訳し直さず、参照実行器と同じに動く。

use proptest::prelude::*;
use sake_wasm::dispatch::{Build, Refused};

use super::harness::{case, compare_case, direct, program, same};

const BUILD: Build = Build([7; 32]);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn saved_narrow_blocks_are_not_translated_again(seed in any::<u64>()) {
        let mut first = direct();
        compare_case(seed, case(seed, 8, false), &mut first).map_err(TestCaseError::fail)?;
        let stored = first.keep(BUILD);
        let mut next = direct();
        prop_assert_eq!(next.recall(BUILD, &stored), Ok(()));
        compare_case(seed, case(seed, 8, false), &mut next).map_err(TestCaseError::fail)?;
        prop_assert_eq!(next.stats().translated, 0);
    }

    #[test]
    fn saved_narrow_blocks_of_other_code_are_not_run(seed in any::<u64>(), other in any::<u64>()) {
        let mut first = direct();
        compare_case(seed, case(seed, 8, false), &mut first).map_err(TestCaseError::fail)?;
        let mut next = direct();
        prop_assert_eq!(next.recall(BUILD, &first.keep(BUILD)), Ok(()));
        compare_case(other, case(other, 8, false), &mut next).map_err(TestCaseError::fail)?;
        prop_assert_eq!(direct().recall(Build([8; 32]), &first.keep(BUILD)), Err(Refused::OtherTranslator));
    }
}

/// SSE と x87 を触るブロックを読んだ統括は、その状態も呼び出しの前後に写す。
#[test]
fn saved_narrow_blocks_keep_their_vector_and_float_state() {
    let code = [
        0x66, 0x0F, 0x6E, 0xC0, // movd xmm0,eax
        0x66, 0x0F, 0xFE, 0xC0, // paddd xmm0,xmm0
        0x66, 0x0F, 0x7E, 0xC3, // movd ebx,xmm0
        0xD9, 0xE8, //             fld1
        0xD9, 0xE8, //             fld1
        0xDE, 0xC1, //             faddp
        0xDB, 0x1C, 0x24, //       fistp dword [esp]
        0x8B, 0x0C, 0x24, //       mov ecx,[esp]
        0xF4, //                   hlt
    ];
    let (ram, mut cpu) = program(&code);
    cpu.set_reg(sake_cpu::Reg::Eax, 21);
    let mut first = direct();
    let expected = same(&mut first, &ram, cpu, None);
    let mut next = direct();
    assert_eq!(next.recall(BUILD, &first.keep(BUILD)), Ok(()));
    assert_eq!(same(&mut next, &ram, cpu, None), expected);
    assert_eq!(next.stats().translated, 0);
}
