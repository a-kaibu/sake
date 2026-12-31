//! 順番の決め方の呼び出し。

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
