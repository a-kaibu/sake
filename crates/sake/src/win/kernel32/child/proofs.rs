//! 子のプロセスの純粋な規則 (`name_ends_at`・`quoted_end`・`with_extension`・`measured_arguments`) の性質。Windows 実機との照合は
//! guest/childproc.c の縦断試験。

use super::shell::{Answer, answer_fields};

/// 起こせば hInstApp 0x2A とハンドル、無ければ 2 と 0。
#[kani::proof]
#[kani::unwind(2)]
fn shell_execute_answer() {
    let handle: u32 = kani::any();
    assert_eq!(answer_fields(Answer::Started(handle)), (0x2A, Some(handle)));
    assert_eq!(answer_fields(Answer::Missing), (2, Some(0)));
    assert_eq!(answer_fields(Answer::Unassociated), (31, Some(0)));
    assert_eq!(answer_fields(Answer::Denied), (5, None));
}
