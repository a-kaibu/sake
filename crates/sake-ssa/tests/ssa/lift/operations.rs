//! フラグや書き先に癖のある命令の試験。

use sake_cpu::exec::BlockLimit;
use sake_ssa::eval::eval;
use sake_ssa::lift::lift;
use sake_cpu::Reg;
use crate::harness::{CODE, Ram, case};
use super::{matches_after_lifting_and_simplifying, rewrites_match};

/// BSF・BSR (32 ビットと 16 ビット、レジスタとメモリ) は、調べる値が 0 なら宛先を変えず ZF だけを立て、
/// 0 でなければ最も下・上の 1 のビットの位置を書く。どの値でも持ち上げたブロックと簡約したブロックは
/// 参照実行器と同じに動く (無作為な列では調べる値が 0 になることがほとんど無いので、ここで 0 を選ぶ)。
#[test]
pub(super) fn bit_scans_keep_the_destination_when_the_source_is_zero() {
    use sake_cpu::Cpu;
    use sake_harness::DATA;
    // bsf eax, ecx / bsr eax, ecx / bsf ax, cx / bsr ax, cx / bsf eax, [esi] / bsr eax, [esi]
    let scans: [&[u8]; 6] = [&[0x0F, 0xBC, 0xC1], &[0x0F, 0xBD, 0xC1], &[0x66, 0x0F, 0xBC, 0xC1], &[0x66, 0x0F, 0xBD, 0xC1], &[0x0F, 0xBC, 0x06], &[0x0F, 0xBD, 0x06]];
    for bytes in scans {
        for source in [0u32, 1, 0x8000_0000, 0x0001_0000, 0x0000_8000, 0x00F0_0F00, u32::MAX] {
            let mut ram = Ram::new(false);
            ram.code_mut().fill(0xF4);
            ram.bytes[..bytes.len()].copy_from_slice(bytes);
            let mut cpu = Cpu::new(CODE);
            cpu.set_reg(Reg::Eax, 0x1234_5678);
            cpu.set_reg(Reg::Ecx, source);
            cpu.set_reg(Reg::Esi, DATA);
            ram.data_mut()[..4].copy_from_slice(&source.to_le_bytes());
            let block = lift(&mut ram.clone(), CODE, None, BlockLimit::MAX);
            assert_eq!(block.steps.len(), 1, "{bytes:02X?}");
            matches_after_lifting_and_simplifying(&block, ram, cpu, &format!("{bytes:02X?} {source:#x}"));
        }
    }
}

/// ROL・ROR (8・16・32 ビット、即値と CL) は、どの回数でも持ち上げたブロックと簡約したブロックが参照実行器と同じに
/// 動く: 回数は 32 で割った余りで、0 ならフラグを変えず、0 でなければ幅で割り切れても CF と OF を変える (無作為な列では
/// 幅の倍数の回数がまれなので、ここで全ての回数を通す)。
#[test]
pub(super) fn rotates_match_the_reference_for_every_count() {
    use sake_cpu::{Cpu, Flags};
    // /0 は ROL、/1 は ROR。
    for modrm in [0xC0u8, 0xC8] {
        for count in 0..=40u8 {
            // 即値 (C0・C1) と CL (D2・D3)。66 は 16 ビット。
            let forms: [Vec<u8>; 6] = [vec![0xC0, modrm, count], vec![0x66, 0xC1, modrm, count], vec![0xC1, modrm, count], vec![0xD2, modrm], vec![0x66, 0xD3, modrm], vec![0xD3, modrm]];
            for bytes in forms {
                for value in [0u32, 1, 0x8000_0000, 0x1234_5678, 0x8000_8081, u32::MAX] {
                    for flags in [0u32, Flags::CF | Flags::OF | Flags::ZF] {
                        let mut ram = Ram::new(false);
                        ram.code_mut().fill(0xF4);
                        ram.bytes[..bytes.len()].copy_from_slice(&bytes);
                        let mut cpu = Cpu::new(CODE);
                        cpu.set_reg(Reg::Eax, value);
                        cpu.set_reg(Reg::Ecx, u32::from(count));
                        cpu.flags = Flags::from_bits(flags);
                        let block = lift(&mut ram.clone(), CODE, None, BlockLimit::MAX);
                        assert_eq!(block.steps.len(), 1, "{bytes:02X?}");
                        matches_after_lifting_and_simplifying(&block, ram, cpu, &format!("{bytes:02X?} {value:#x}"));
                    }
                }
            }
        }
    }
}

/// LOCK CMPXCHG8B (宛先は ESI の番地。データの端・頁の境・メモリの外を含み、半分は EDX:EAX が宛先と等しい) を持ち上げた
/// ブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
pub(super) fn cmpxchg8b_blocks_match_the_reference() {
    let (mut equal, mut unequal, mut faults) = (0usize, 0usize, 0usize);
    for seed in 0..3000u64 {
        let mut rng = sake_harness::Rng::new(seed);
        let mut case = case(seed, 1);
        case.ram.code_mut().fill(0xF4);
        // lock cmpxchg8b [esi]
        case.ram.bytes[..4].copy_from_slice(&[0xF0, 0x0F, 0xC7, 0x0E]);
        let size = u32::try_from(case.ram.bytes.len()).unwrap();
        let offset = if rng.below(4) == 0 { size.wrapping_sub(u32::from(rng.byte() & 15)) } else { size / 2 + u32::from(rng.half() & 0x1FFF) };
        case.cpu.set_reg(Reg::Esi, CODE.wrapping_add(offset));
        if let Some(found) = usize::try_from(offset).ok().and_then(|at| case.ram.bytes.get(at..at + 8))
            && rng.chance()
        {
            let found = u64::from_le_bytes(found.try_into().unwrap());
            case.cpu.set_reg(Reg::Eax, sake_cpu::alu::low32(found));
            case.cpu.set_reg(Reg::Edx, sake_cpu::alu::low32(found >> 32));
        }
        let block = rewrites_match(seed, &case);
        assert_eq!(block.steps.len(), 1, "種 {seed}");
        let ran = eval(&block, &case.cpu, &mut case.ram.clone()).unwrap();
        match ran.fault {
            Some(_) => faults += 1,
            None if ran.cpu.flags.any(sake_cpu::Flags::ZF) => equal += 1,
            None => unequal += 1,
        }
    }
    assert!(equal > 500 && unequal > 500 && faults > 200, "等しい {equal}、違う {unequal}、失敗 {faults}");
}
