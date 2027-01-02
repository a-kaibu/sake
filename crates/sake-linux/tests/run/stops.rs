//! 扱わない使い方で止まる呼び出し。

use sake_linux::end::{Case, End, Unsupported};
use sake_linux::run::Options;

use super::{Whole, image, start};

/// `SCHED_NORMAL` の他の決め方 (SCHED_BATCH) を求める `sched_setattr` は、扱わない使い方で止まる。
#[test]
fn another_scheduling_policy_stops_with_its_name() {
    // sub esp, 56; mov dword [esp], 56; mov dword [esp + 4], 3; mov eax, 351; xor ebx, ebx; mov ecx, esp; xor edx, edx; int 0x80
    let code = [0x83, 0xEC, 56, 0xC7, 0x04, 0x24, 56, 0, 0, 0, 0xC7, 0x44, 0x24, 4, 3, 0, 0, 0, 0xB8, 0x5F, 1, 0, 0, 0x31, 0xDB, 0x89, 0xE1, 0x31, 0xD2, 0xCD, 0x80];
    let (outcome, _) = start(&image(&code), &mut Whole(&[]), Options::default());
    assert_eq!(outcome.end, End::Unsupported(Unsupported::Use { call: 351, case: Case::Scheduling }));
}

#[test]
fn pipe_controls_without_an_answer_stop_with_their_name() {
    // mov eax, 54; mov ebx, 1; mov ecx, 命令; int 0x80
    for command in [0x541Bu32, 0x5452, 0x5460, 0x5400, 0, u32::MAX] {
        let mut code = vec![0xB8, 54, 0, 0, 0, 0xBB, 1, 0, 0, 0, 0xB9];
        code.extend(command.to_le_bytes());
        code.extend([0xCD, 0x80]);
        let (outcome, _) = start(&image(&code), &mut Whole(&[]), Options::default());
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Use { call: 54, case: Case::PipeControl }), "{command:#x}");
    }
}

/// 始めから開いている出力への `FIONBIO` は答える (番地 0 の値は EFAULT)。
#[test]
fn nonblocking_on_a_starting_descriptor_reads_its_argument() {
    // mov eax, 54; mov ebx, 1; mov ecx, 0x5421; xor edx, edx; int 0x80; mov ebx, eax; neg ebx; mov eax, 1; int 0x80
    let code = [0xB8, 54, 0, 0, 0, 0xBB, 1, 0, 0, 0, 0xB9, 0x21, 0x54, 0, 0, 0x31, 0xD2, 0xCD, 0x80, 0x89, 0xC3, 0xF7, 0xDB, 0xB8, 1, 0, 0, 0, 0xCD, 0x80];
    let (outcome, _) = start(&image(&code), &mut Whole(&[]), Options::default());
    assert_eq!(outcome.end, End::Exited(14));
}
