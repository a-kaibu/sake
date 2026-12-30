//! キーの状態の性質。

use super::queueless;

#[test]
fn a_thread_without_a_queue_has_five_toggles() {
    let toggled: Vec<usize> = queueless().iter().enumerate().filter(|&(_, &byte)| byte != 0).map(|(vk, _)| vk).collect();
    assert_eq!(toggled, [0x02, 0xF0, 0xF3, 0xF6, 0xFB]);
    assert!(queueless().iter().all(|&byte| byte < 2));
}
