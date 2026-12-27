//! 画素の平均の Kani の証明。

use super::plane::{average, average_of_four};

/// 二つと四つの画素の平均は、広い整数で足して 0.5 を切り上げた商。
#[kani::proof]
#[kani::unwind(1)]
fn averages_round_half_up() {
    let [a, b, c, d]: [u8; 4] = kani::any();
    let [wa, wb, wc, wd] = [u32::from(a), u32::from(b), u32::from(c), u32::from(d)];
    assert!(u32::from(average(a, b)) == (wa + wb + 1) / 2);
    assert!(u32::from(average_of_four(a, b, c, d)) == (wa + wb + wc + wd + 2) / 4);
}
