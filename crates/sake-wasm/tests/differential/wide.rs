//! 64 ビットの x86 のブロックの module を wasmi で動かし、参照実行器 (sake-x64) と照合する。

use sake_harness::Rng;
use sake_harness::wide::{CODE, Case, DATA, END, READ_ONLY};
use sake_ssa::ir::Wide;
use sake_ssa::simplify::simplify;
use sake_ssa::x64::X64;
use sake_wasm::abi::{Bases, Code};
use sake_wasm::wide::dispatch::Arch;
use sake_wasm::wide::head::Head;
use sake_wasm::wide::{Far, MemoryPath, abi, answer, module, module_with_memory};
use sake_x64::{Cpu, Reg};
use wasmi::Engine;

use super::wide_module::{Loaded, REGION, Table, case, compare, lifted, modules_match};

mod sign_extension;

/// 持ち上げる命令の場合。奇数の種では、最後に先頭へ戻る条件分岐を足す。
fn looped_case(seed: u64) -> Case<Cpu> {
    let mut case = case::<X64>(seed);
    if seed % 2 == 1 {
        let back = 0i32.strict_sub_unsigned(u32::try_from(case.len).unwrap()).strict_sub(6);
        let condition = 0x80 | (Rng::new(seed).byte() & 0x0F);
        let [a, b, c, d] = back.to_le_bytes();
        case.ram.bytes[case.len..][..6].copy_from_slice(&[0x0F, condition, a, b, c, d]);
    }
    case
}

/// 無作為な命令の列の module は参照実行器と同じに動く。
#[test]
fn x64_modules_run_the_same_as_the_reference() {
    modules_match::<X64>(looped_case);
    // add rax,rcx; jmp +0 (a standalone block, no repeated rounds).
    super::wide_module::check_standalone_budget::<X64>(&program(&[0x48, 0x01, 0xC8, 0xEB, 0], 1));
}

/// 命令の列 `code` と、カウンタ RCX が `rounds` の場合。
pub(super) fn program(code: &[u8], rounds: u64) -> Case<Cpu> {
    let mut case = case::<X64>(0);
    case.ram.bytes[..0x100].fill(0xF4);
    case.ram.bytes[..code.len()].copy_from_slice(code);
    case.cpu.set_reg(Reg::Rcx, rounds);
    case.cpu.set_reg(Reg::Rsi, DATA);
    case.len = code.len();
    case
}

/// 先頭へ戻る module は、実行量のある間、一度の呼び出しで周を続ける。フラグを読まない周も、次の周がフラグを読む周も同じ。
#[test]
fn an_x64_loop_runs_many_rounds_in_one_call() {
    let (engine, head) = (Engine::default(), Head::new());
    for (code, count) in [
        // add rax,rcx; dec rcx; jne
        (&[0x48, 0x01, 0xC8, 0x48, 0xFF, 0xC9, 0x75, 0xF8][..], 3u64),
        // adc rax,rcx; mov [rsi],rax; dec rcx; jne (CF を次の周が読む)
        (&[0x48, 0x11, 0xC8, 0x48, 0x89, 0x06, 0x48, 0xFF, 0xC9, 0x75, 0xF5], 4),
        // xchg rax,rbx; add rbx,[rsi]; sub rcx,1; jne
        (&[0x48, 0x93, 0x48, 0x03, 0x1E, 0x48, 0x83, 0xE9, 0x01, 0x75, 0xF5], 4),
    ] {
        let case = program(code, 100);
        let block = simplify(&lifted::<X64>(&case));
        assert_eq!(u64::try_from(block.steps.len()).unwrap(), count);
        for (budget, expected, steps) in [(1000, Code::Next, 100 * count), (50 * count, Code::Short, 50 * count), (50 * count + 1, Code::Short, 50 * count)] {
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Full);
            assert_eq!(compare("周", &mut loaded, &block, &case, budget), (expected, steps), "{code:x?} 実行量 {budget}");
        }
    }
}

/// 表に載った頁の中のアクセスは import を呼ばず、頁をまたぐものと、命令の頁への書き込みは呼ぶ。
#[test]
fn x64_accesses_take_the_fast_path() {
    let (engine, head) = (Engine::default(), Head::new());
    let end = DATA + 0x1000;
    // [rsi] を読んで、続く所へ書く。
    for (code, bytes) in [
        // mov rax,[rsi]; mov [rsi+8],rax
        (&[0x48, 0x8B, 0x06, 0x48, 0x89, 0x46, 0x08][..], 8u64),
        // movdqu xmm0,[rsi]; movdqu [rsi+0x10],xmm0
        (&[0xF3, 0x0F, 0x6F, 0x06, 0xF3, 0x0F, 0x7F, 0x46, 0x10], 16),
    ] {
        let both = end.strict_sub(bytes.strict_mul(2));
        for (rsi, table, calls) in [
            (DATA, Table::Full, 0),
            (DATA, Table::Empty, 2),
            (both, Table::Full, 0),
            (both.strict_add(1), Table::Full, 1),
            (end.strict_sub(bytes), Table::Full, 0),
            (end.strict_sub(1), Table::Full, 1),
            (CODE + 0x100, Table::Full, 1),
        ] {
            let mut case = program(code, 0);
            case.cpu.set_reg(Reg::Rsi, rsi);
            let block = simplify(&lifted::<X64>(&case));
            let mut loaded = Loaded::new(&engine, &head, &block, &case, table);
            assert_eq!(compare("速い経路", &mut loaded, &block, &case, 2), (Code::Next, 2));
            assert_eq!(loaded.store.data().calls, calls, "{bytes} {rsi:#x} {table:?}");
        }
    }
}

/// 番号と演算は一対一で、知らない番号は拒む。
#[test]
fn far_codes_round_trip() {
    let known: Vec<Far> = [Far::MulHigh, Far::MulHighU].into_iter().chain(Wide::ALL.into_iter().map(Far::Wide)).chain((1..=24).map(Far::Flags)).collect();
    let codes: sake_ordered::BTreeSet<u32> = known.iter().map(|far| far.code()).collect();
    assert_eq!(codes.len(), known.len());
    for far in known {
        assert_eq!(Far::from_code(far.code()), Some(far));
        assert!(answer::<X64>(far.code(), [1, 2, 3]).is_some(), "{far:?}");
    }
    for unknown in [8, 63, 64, 64 + 25, u32::MAX] {
        assert_eq!(answer::<X64>(unknown, [1, 2, 3]), None, "{unknown}");
    }
}

/// 次の周の途中で失敗しても、前の周が変えた DF が、遅延した形で書くフラグの中に残る。
#[test]
fn a_fault_in_a_later_x64_round_keeps_the_flags_of_the_earlier_one() {
    let (engine, head) = (Engine::default(), Head::new());
    // adc rbx,0; cmp rax,1; mov rdx,[rsi]; add rsi,0x3000; std; dec rcx; jne
    let code = [0x48, 0x83, 0xD3, 0x00, 0x48, 0x83, 0xF8, 0x01, 0x48, 0x8B, 0x16, 0x48, 0x81, 0xC6, 0x00, 0x30, 0x00, 0x00, 0xFD, 0x48, 0xFF, 0xC9, 0x75, 0xE8];
    let case = program(&code, 100);
    let block = simplify(&lifted::<X64>(&case));
    let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Full);
    // 領域は 5 頁なので、三周目の読み出しが失敗する。
    assert_eq!(compare("途中の失敗", &mut loaded, &block, &case, 1000), (Code::Interpret, 2 * 7 + 2));
}

/// 割り算は、上位が 0・上位が下位の符号の広がりの形 (Wasm の一語の割り算で書く) も、他の形も、境の値で参照実行器と同じに動く。
#[test]
fn x64_divisions_match_the_reference_at_the_edges() {
    const EDGES: [u64; 9] = [0, 1, 2, 7, 0x8000_0000, 0xFFFF_FFFF, i64::MIN.cast_unsigned(), u64::MAX - 1, u64::MAX];
    let (engine, head) = (Engine::default(), Head::new());
    for before in [&[0x48, 0x99][..], &[0x31, 0xD2], &[0x99], &[0x90]] {
        for divide in [&[0x48, 0xF7, 0xF1][..], &[0x48, 0xF7, 0xF9], &[0xF7, 0xF1], &[0xF7, 0xF9]] {
            // cqo・xor edx,edx・cdq・nop の後に div・idiv
            let code = [before, divide].concat();
            let mut case = program(&code, 0);
            let block = simplify(&lifted::<X64>(&case));
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            for (rax, rcx) in EDGES.into_iter().flat_map(|rax| EDGES.into_iter().map(move |rcx| (rax, rcx))) {
                for rdx in [0, 1, u64::MAX] {
                    for (reg, value) in [(Reg::Rax, rax), (Reg::Rcx, rcx), (Reg::Rdx, rdx)] {
                        case.cpu.set_reg(reg, value);
                    }
                    compare("割り算", &mut loaded, &block, &case, 2);
                }
            }
        }
    }
}

/// 知らない演算の番号の状態は読み戻さず、CPU の状態を変えない。
#[test]
fn an_unknown_lazy_code_changes_nothing() {
    let mut cpu = Cpu::new(CODE);
    let mut bytes = X64::encode(&cpu, Bases { tlb: 0, region: REGION });
    bytes[usize::try_from(abi::NEXT).unwrap()] = 0x55;
    bytes[usize::try_from(abi::LAZY_OP).unwrap()] = 25;
    assert_eq!(X64::decode_state(&bytes, &mut cpu), None);
    assert_eq!(cpu, Cpu::new(CODE));
    bytes[usize::try_from(abi::LAZY_OP).unwrap()] = 24;
    assert_eq!(X64::decode_state(&bytes, &mut cpu), Some(0));
    assert_eq!(cpu.rip & 0xFF, 0x55);
}

/// Both the wide word result and conditional use of a comparison retain
/// their original type and behavior when emitted as i64.eqz.
#[test]
fn x64_zero_equality_uses_eqz_and_matches_the_reference() {
    for (bytes, steps) in [
        (&[0x48, 0x85, 0xc0, 0x0f, 0x94, 0xc0, 0xeb, 0][..], 3), // test rax,rax; setz al; jmp +0
        (&[0x48, 0x85, 0xc0, 0x74, 2][..], 2), // test rax,rax; jz +2
    ] {
        for value in [0, 1, 0x8000_0000_0000_0000, u64::MAX] {
            let mut case = program(bytes, 1);
            case.cpu.set_reg(Reg::Rax, value);
            super::wide_module::check_zero_comparison::<X64>(&case, steps);
        }
    }
}

fn operator_count(wasm: &[u8]) -> usize {
    wasmparser::Parser::new(0).parse_all(wasm).filter_map(|payload| {
        if let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            let mut count = 0usize;
            while !reader.eof() {
                let _op = reader.read().unwrap();
                count = count.strict_add(1);
            }
            Some(count)
        } else {
            None
        }
    }).sum()
}

/// 表を利用しない形は、空の表を持つ形と同じ import・状態・停止で、表を確かめる命令を作らない。
#[test]
fn x64_import_only_accesses_match_the_empty_table() {
    let (engine, head) = (Engine::default(), Head::new());
    for (code, removed) in [
        (&[0x8A, 0x06, 0x88, 0x46, 1][..], 61usize), // byte
        (&[0x66, 0x8B, 0x06, 0x66, 0x89, 0x46, 2], 65),
        (&[0x8B, 0x06, 0x89, 0x46, 4], 65),
        (&[0x48, 0x8B, 0x06, 0x48, 0x89, 0x46, 8], 65),
        (&[0xF3, 0x0F, 0x6F, 0x06, 0xF3, 0x0F, 0x7F, 0x46, 16], 65),
    ] {
        let case = program(code, 2);
        let block = simplify(&lifted::<X64>(&case));
        let blocks = core::slice::from_ref(&block);
        let guarded = module(&head, blocks).unwrap();
        assert_eq!(guarded, module_with_memory(&head, blocks, MemoryPath::Guarded).unwrap());
        let imports = module_with_memory(&head, blocks, MemoryPath::ImportOnly).unwrap();
        assert_eq!(operator_count(&guarded).checked_sub(operator_count(&imports)), Some(removed));
        let mut looped = code.to_vec();
        looped.extend_from_slice(&[0x48, 0xFF, 0xC9, 0x75]); // dec rcx; jne
        let back = i8::try_from(looped.len().strict_add(1)).unwrap();
        looped.push(back.wrapping_neg().cast_unsigned());
        for bytes in [code, looped.as_slice()] {
            for addr in [DATA, DATA + 1, DATA + 0xFFF, END - 1, READ_ONLY, CODE] {
                let mut case = program(bytes, 2);
                case.cpu.set_reg(Reg::Rsi, addr);
                let block = simplify(&lifted::<X64>(&case));
                let count = u64::try_from(block.steps.len()).unwrap();
                for budget in [count.strict_sub(1), count, count.strict_mul(2)] {
                    let mut guarded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
                    let mut imports = Loaded::with_memory(&engine, &head, &block, &case, Table::Empty, MemoryPath::ImportOnly);
                    assert_eq!(compare("表が空", &mut guarded, &block, &case, budget), compare("import", &mut imports, &block, &case, budget));
                    assert_eq!(guarded.store.data().calls, imports.store.data().calls);
                }
            }
        }
    }
}

/// 32 ビットの積の結果は両方の引数の幅に収まり、書き戻す前にもう一度幅を切らない。
#[test]
fn x64_dword_and_needs_no_result_mask() {
    use sake_ssa::ir::{Bin, Node};
    // and eax,ecx; jmp +0
    let bytes = [0x21, 0xc8, 0xeb, 0];
    for (a, b) in [(0, u64::MAX), (u64::MAX, 0xFFFF_FFFF_8000_0001), (0xA5A5_A5A5_FF00_FF00, 0x5A5A_5A5A_00FF_00FF)] {
        let mut case = program(&bytes, b);
        case.cpu.set_reg(Reg::Rax, a);
        let block = simplify(&lifted::<X64>(&case));
        let result = block.steps[0].after.regs[0];
        let Some(Node::Bin(Bin::And, left, right)) = block.node(result) else { panic!("結果は積である") };
        assert!(block.constant(left).is_none() && block.constant(right).is_none());
        super::wide_module::check_standalone_budget::<X64>(&case);
    }
}
