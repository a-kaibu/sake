//! パスの問い合わせの答えの性質。

use super::directory_answer;

/// 任意の属性で、PathIsDirectory の答えが FILE_ATTRIBUTE_DIRECTORY のビットだけであること。
#[kani::proof]
#[kani::unwind(1)]
fn path_look_answers() {
    let bits: u32 = kani::any();
    let answer = directory_answer(bits);
    assert!(answer & !0x10 == 0 && answer == bits & 0x10);
}
