//! 53 ビットでない精度の命令の試験。

use sake_wasm::compiler::{Compiler, Shape};
use crate::harness::{CODE, direct, eager, same_for};
use crate::x87::entry;

/// 80 ビットの形でしか計算できない命令 (80 ビットの読み書き、定数、三角関数・対数・べき乗、FSCALE・FXTRACT・余り、FXAM・FNCLEX) は、
/// どの精度・丸めの方向でも module の中で計算し (参照実行器へ抜けない)、参照実行器と等しい。
#[test]
pub(super) fn wide_instructions_stay_in_the_module_at_every_precision_and_rounding() {
    let bodies: [&[u8]; 6] = [
        // fldpi; fldl2e; fldl2t; fldlg2; fldln2; faddp ×4; fstp tbyte [esp-40]; fld tbyte [esp-40]; fxam; fnstsw ax; fnclex; fstp st0
        &[
            0xD9, 0xEB, 0xD9, 0xEA, 0xD9, 0xE9, 0xD9, 0xEC, 0xD9, 0xED, 0xDE, 0xC1, 0xDE, 0xC1, 0xDE, 0xC1, 0xDE, 0xC1, 0xDB, 0x7C, 0x24, 0xD8, 0xDB, 0x6C, 0x24, 0xD8, 0xD9, 0xE5, 0xDF, 0xE0,
            0xDB, 0xE2, 0xDD, 0xD8,
        ],
        // fld1; fld st1; fyl2x; fld st0; frndint; fsub st1,st0; fxch; f2xm1; fld1; faddp; fscale; fstp st1; fstp st0 (べき乗)
        &[0xD9, 0xE8, 0xD9, 0xC1, 0xD9, 0xF1, 0xD9, 0xC0, 0xD9, 0xFC, 0xDC, 0xE9, 0xD9, 0xC9, 0xD9, 0xF0, 0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xFD, 0xDD, 0xD9, 0xDD, 0xD8],
        // fld st0; fsin; fnstsw ax; fstp st0; fld st0; fcos; fnstsw ax; fstp st0; fld st0; fptan; fnstsw ax; fstp st0; fstp st0
        &[
            0xD9, 0xC0, 0xD9, 0xFE, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC0, 0xD9, 0xFF, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC0, 0xD9, 0xF2, 0xDF, 0xE0, 0xDD, 0xD8, 0xDD, 0xD8,
        ],
        // fld st0; fsincos; fnstsw ax; fpatan; fnstsw ax; fstp st0
        &[0xD9, 0xC0, 0xD9, 0xFB, 0xDF, 0xE0, 0xD9, 0xF3, 0xDF, 0xE0, 0xDD, 0xD8],
        // fld st1; fld st1; fprem; fnstsw ax; fstp st0; fld st1; fprem1; fnstsw ax; fstp st1; fxtract; faddp; fnstsw ax; fstp st0
        &[
            0xD9, 0xC1, 0xD9, 0xC1, 0xD9, 0xF8, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC1, 0xD9, 0xF5, 0xDF, 0xE0, 0xDD, 0xD9, 0xD9, 0xF4, 0xDE, 0xC1, 0xDF, 0xE0, 0xDD, 0xD8,
        ],
        // fld1; fld dword [esp-8]; fyl2xp1; fnstsw ax; fstp st0
        &[0xD9, 0xE8, 0xD9, 0x44, 0x24, 0xF8, 0xD9, 0xF9, 0xDF, 0xE0, 0xDD, 0xD8],
    ];
    for body in bodies {
        for control in [0x027F_u16, 0x137F, 0x0F7F, 0x077F, 0x0B7F, 0x007F] {
            for status in [0u16, 0x20] {
                let (ram, cpu) = entry(body, &[(8, &0.2f32.to_le_bytes())], &[1.1, 0.3], control, status);
                let mut translator = direct();
                for _ in 0..2 {
                    same_for(&mut translator, &ram, cpu, None, 300);
                }
                let stats = translator.stats();
                // 実行量の尽きる終わりの一周だけは参照実行器が実行する。
                assert!(stats.optimized_steps > 540 && stats.fallbacks.inside == 0, "{body:02x?} {control:#06x} {status:#x}: {stats:?}");
            }
        }
    }
}

/// 53 ビットの精度でも、80 ビットの形でしか計算できない命令を持つブロックは初めから 80 ビットの形で作り、持たないブロックは
/// 倍精度の形のまま。80 ビットの形にしかならない入口は、倍精度の形の module に一緒には入らない。
#[test]
pub(super) fn blocks_with_wide_instructions_take_the_extended_form() {
    // fld st0; fmul st0,st0; (fldpi; fstp st0;) fstp st0
    let (plain, wide): (&[u8], &[u8]) = (&[0xD9, 0xC0, 0xD8, 0xC8, 0xDD, 0xD8], &[0xD9, 0xC0, 0xD8, 0xC8, 0xD9, 0xEB, 0xDD, 0xD8, 0xDD, 0xD8]);
    for (body, compiler) in [(plain, Compiler::default()), (wide, Compiler::shaped(Shape::Extended))] {
        for make in [direct, eager] {
            let (ram, cpu) = entry(body, &[], &[1.1], 0x027F, 0x20);
            let made = compiler.compile(CODE, &ram.bytes[..body.len().checked_add(2).unwrap()], None).unwrap().block;
            let mut translator = make();
            same_for(&mut translator, &ram, cpu, None, 100);
            assert_eq!(translator.block(CODE), Some(&made), "{body:02x?}");
            // baseline の一周だけは x87 の命令ごとに抜ける。
            assert!(translator.stats().fallbacks.inside < 6, "{body:02x?}: {:?}", translator.stats());
        }
    }
}

/// 倍精度の形のブロックが遅延した C1 は、続く 80 ビットの形のブロックの入口で作り、参照実行器へ抜けずに FNSTSW が読む。
#[test]
pub(super) fn a_deferred_c1_is_settled_at_the_entry_of_an_extended_block() {
    // fld st0; 計算; jmp +0; fnstsw word [esp-32]; fldpi; fstp st0; fstp st0
    let calculations: [&[u8]; 8] = [
        &[0xD8, 0xF2],             // fdiv st0,st2
        &[0xD8, 0xFA],             // fdivr st0,st2
        &[0xD8, 0xC2],             // fadd st0,st2
        &[0xD8, 0xE2],             // fsub st0,st2
        &[0xD8, 0xCA],             // fmul st0,st2
        &[0xD9, 0xFA],             // fsqrt
        &[0xD9, 0xFC],             // frndint
        &[0xDB, 0x54, 0x24, 0xE8], // fist dword [esp-24]
    ];
    for calculation in calculations {
        for (a, b) in [(1.1, 3.0), (1.7, 3.0), (2.3, 0.7)] {
            let body = [&[0xD9, 0xC0], calculation, &[0xEB, 0x00, 0xDD, 0x7C, 0x24, 0xE0, 0xD9, 0xEB, 0xDD, 0xD8, 0xDD, 0xD8]].concat();
            let (ram, cpu) = entry(&body, &[], &[a, b], 0x027F, 0x20);
            // 入口のブロックの後だけで止め、FNSTSW の書いた値を比べる。
            for budget in [4, 300] {
                let mut translator = direct();
                same_for(&mut translator, &ram, cpu, None, budget);
                assert_eq!(translator.stats().fallbacks.inside, 0, "{calculation:02x?} {a} {b}: {:?}", translator.stats());
            }
        }
    }
}
