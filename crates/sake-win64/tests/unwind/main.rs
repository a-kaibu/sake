//! 巻き戻しを、命令を実行した結果と照らす。
//!
//! clang が作った x64 の DLL (guest/x64/parts.c) の全ての関数を、無作為な状態から参照実行器 (sake-x64) で動かし、
//! 止まった全ての位置で巻き戻す。答えは、関数を呼んだときの状態そのもの: 保つ約束のレジスタ、戻り先、戻った後の RSP。
//! 条件の分かれ道は無作為に選ぶので、どの終わり方も通る。呼び出した先は動かさず、すぐ戻ったものとする。
//! clang の作らない形 (続きの情報、別の項目を指す項目、割り込みの枠、版 2) は、手で組んだバイト列で確かめる。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap) を使う。
#[cfg(test)]
mod made;
#[cfg(test)]
mod world;
#[cfg(test)]
mod executed {
    use sake_ordered::{BTreeMap, BTreeSet};

    use object::LittleEndian as LE;
    use object::read::pe::PeFile64;
    use sake_harness::Rng;
    use sake_win64::unwind::{Function, unwind};
    use sake_x64::Reg;
    use sake_x64::exec::{fetch_decode, step_inst};
    use sake_x64::inst::{Branch, Op};

    use crate::world::{RETURN, STACK, World, differences, state};

    /// 一つの関数を始めから動かす回数と、一回の命令の数の上限。
    const TRIES: u32 = 40;
    const STEPS: u32 = 400;

    /// 望む番地に置いたイメージ。
    fn world(file: &[u8]) -> World {
        // object は揃った番地の内容だけを読む。
        let file = &*file.to_vec();
        let pe = PeFile64::parse(file).unwrap();
        let base = pe.nt_headers().optional_header.image_base.get(LE);
        let mut image = vec![0; usize::try_from(pe.nt_headers().optional_header.size_of_image.get(LE)).unwrap()];
        for section in pe.section_table().iter() {
            let data = section.pe_data(file).unwrap();
            let at = usize::try_from(section.virtual_address.get(LE)).unwrap();
            image.iter_mut().skip(at).zip(data).for_each(|(place, byte)| *place = *byte);
        }
        let directory = pe.data_directory(object::pe::IMAGE_DIRECTORY_ENTRY_EXCEPTION).unwrap();
        let (at, len) = (directory.virtual_address.get(LE), directory.size.get(LE));
        let rows = image.get(usize::try_from(at).unwrap()..).and_then(|rows| rows.get(..usize::try_from(len).unwrap())).unwrap();
        let table = rows.as_chunks().0.iter().copied().map(Function::from_bytes);
        World { base, table: table.collect(), image, written: BTreeMap::new(), seed: 0 }
    }

    /// 一つの関数を一回動かす。通った位置を `seen` に足し、戻るか別の関数へ移ったら真。
    fn walk(world: &mut World, function: Function, rng: &mut Rng, seen: &mut BTreeSet<u64>) -> bool {
        let [start, end] = [function.start, function.end].map(|rva| world.base.wrapping_add(rva.into()));
        world.written.clear();
        world.seed = rng.next();
        world.write(STACK, &RETURN.to_le_bytes());
        let mut cpu = state(rng, start);
        let called = cpu;
        for _ in 0..STEPS {
            if cpu.rip == RETURN {
                assert_eq!(differences(&cpu, &called), Vec::<String>::new(), "関数が約束を守って戻らない");
                return true;
            }
            if !(start..end).contains(&cpu.rip) {
                return cpu.reg(Reg::Rsp) == STACK;
            }
            seen.insert(cpu.rip);
            let done = unwind(cpu, world.base, function, world).unwrap();
            assert_eq!(differences(&done.caller, &called), Vec::<String>::new(), "関数 {start:x} の {:x}", cpu.rip);
            assert_eq!(done.handler, None);
            let inst = fetch_decode(world, cpu.rip).unwrap();
            let next = cpu.rip.wrapping_add(inst.len.into());
            if let Op::Branch(Branch::Jcc { target, .. }) = inst.op {
                cpu.rip = if rng.below(2) == 0 { target } else { next };
            } else if matches!(inst.op, Op::Branch(Branch::Call { .. })) {
                cpu.rip = next;
                // スタックを確かめる __chkstk だけは、直後に使う RAX を保つ約束。
                let grows = [[0x48, 0x29, 0xC4], [0x48, 0x2B, 0xE0]].iter().any(|code| code.iter().zip(next..).all(|(byte, at)| world.byte(at) == *byte));
                for reg in [Reg::Rax, Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9, Reg::R10, Reg::R11] {
                    if !(grows && reg == Reg::Rax) {
                        cpu.set_reg(reg, rng.next() >> 18);
                    }
                }
            } else if step_inst(&mut cpu, world, inst).is_err() {
                return false;
            }
        }
        false
    }

    #[test]
    fn every_point_of_a_function_unwinds_to_its_caller() {
        let mut world = world(sake_testkit::x64::PARTS);
        let mut rng = Rng::new(0x5EED);
        for function in world.table.clone() {
            let mut seen = BTreeSet::new();
            let ended = (0..TRIES).filter(|_| walk(&mut world, function, &mut rng, &mut seen)).count();
            assert!(ended > 0, "関数 {:x} が一度も終わらない", function.start);
            // 分かれ道は無作為なので、関数の全ての命令を通る。
            let mut at = world.base + u64::from(function.start);
            while at < world.base + u64::from(function.end) {
                let inst = fetch_decode(&mut world, at).unwrap();
                assert!(seen.contains(&at) || matches!(inst.op, Op::Nop), "関数 {:x} の {:x} を通らない", function.start, at - world.base);
                at += u64::from(inst.len);
            }
        }
    }
}
