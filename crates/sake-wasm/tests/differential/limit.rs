//! ブロックの命令の数の上限 (`TargetProfile::block_limit`) を、参照実行器でまとめて走らせる冷たい入口・
//! baseline・最適化の段の全てが守る。上限を変えても止まり方・命令の数・状態・メモリは参照実行器と等しい。

use sake_cpu::exec::BlockLimit;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasm::{TargetProfile, Tiering};
use sake_wasm::region::Regions;
use sake_wasmi::Wasmi;

use super::harness::{CODE, Jit, case, compare_case, program, same_for};

/// 比べる上限。
const COUNTS: [u16; 5] = [1, 8, 16, 32, 64];

/// 翻訳の形の全て (冷たい入口を数える形を含む) を、上限 `limit` で。
fn profiles(limit: BlockLimit) -> [TargetProfile; 4] {
    [
        TargetProfile { block_limit: limit, ..TargetProfile::BASELINE },
        TargetProfile { block_limit: limit, tiering: Tiering::After(1), translate_after: 0, batch_after: 0, regions: sake_wasm::region::Regions::Joined },
        TargetProfile { block_limit: limit, ..TargetProfile::OPTIMIZED_AT_ONCE },
        TargetProfile { block_limit: limit, ..TargetProfile::OPTIMIZING },
    ]
}

/// NOP を 96 個並べ、先頭へ戻るループ (97 命令)。
fn nop_loop() -> Vec<u8> {
    let mut code = vec![0x90u8; 96];
    // jmp rel32 (先頭へ): 次の命令の番地からの差。
    let back = i32::try_from(code.len().checked_add(5).unwrap()).unwrap().wrapping_neg();
    code.push(0xE9);
    code.extend(back.to_le_bytes());
    code
}

#[test]
fn every_block_limit_holds_in_every_tier() {
    let code = nop_loop();
    let instructions = 97u32;
    for count in COUNTS {
        let limit = BlockLimit::new(usize::from(count)).unwrap();
        // 区切りをブロックごとに数えるので、領域にまとめない。
        for profile in profiles(limit).map(|profile| TargetProfile { regions: Regions::Single, ..profile }) {
            let (ram, cpu) = program(&code);
            let mut translator: Jit = Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
            // 冷たい回・baseline の回・最適化の段の回の全てを通るだけ周回する。
            for _ in 0..4 {
                same_for(&mut translator, &ram, cpu, None, u64::from(instructions).saturating_mul(12));
            }
            // ブロックの先頭は上限ごとの区切り (冷たい入口も翻訳したブロックも同じ区切りで入る)。
            let mut at = 0u32;
            let mut starts = 0usize;
            while at < instructions {
                let start = CODE.checked_add(at).unwrap();
                let block = translator.block(start).unwrap_or_else(|| panic!("上限 {count} {profile:?}: {start:#x} にブロックが無い"));
                assert!(block.insts <= usize::from(count), "上限 {count} {profile:?}: {start:#x} のブロックが {} 命令", block.insts);
                let expected = usize::try_from(instructions.saturating_sub(at).min(u32::from(count))).unwrap();
                assert_eq!(block.insts, expected, "上限 {count} {profile:?}: {start:#x}");
                at = at.saturating_add(u32::from(count));
                starts = starts.saturating_add(1);
            }
            assert_eq!(translator.blocks(), starts, "上限 {count} {profile:?}");
            if profile.tiering != Tiering::Baseline {
                assert!(translator.stats().optimized > 0, "上限 {count} {profile:?}: 最適化の段を通っていない");
            }
        }
    }
}

#[test]
fn random_programs_match_the_reference_under_every_block_limit() {
    for count in COUNTS {
        let limit = BlockLimit::new(usize::from(count)).unwrap();
        for profile in profiles(limit) {
            for seed in 0..120u64 {
                // 場合ごとに別の統括 (同じ番地に別のコードを置くメモリは、世代が同じなので同じメモリに見える)。
                let mut translator: Jit = Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
                let length = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
                for _ in 0..COLD_REPEATS {
                    compare_case(seed, case(seed, length, seed % 3 == 0), &mut translator).unwrap_or_else(|error| panic!("上限 {count} {profile:?}: {error}"));
                }
            }
        }
    }
}

/// 冷たい入口 ([`TargetProfile::OPTIMIZING`] の回数) を越えて最適化の段で走るまで同じ場合を繰り返す回数。
const COLD_REPEATS: u32 = TargetProfile::OPTIMIZING.translate_after.saturating_add(2);
