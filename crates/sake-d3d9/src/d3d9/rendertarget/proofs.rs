//! 使えるテクスチャのメモリの量の Kani の証明。

use super::texture_memory_left;

/// 答えは 1 MiB の倍数で、装置の 4 GiB から使った量を引いた量との差は半歩以内 (収まる最大の倍数で止まるときを除く)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_texture_memory() {
    let used: u64 = kani::any();
    let answer = texture_memory_left(used);
    assert_eq!(answer & 0xF_FFFF, 0);
    let left = (1u64 << 32).saturating_sub(used);
    let away = u64::from(answer).abs_diff(left);
    assert!(away <= 1 << 19 || (answer == 0xFFF0_0000 && left >= 0xFFF8_0000));
}
