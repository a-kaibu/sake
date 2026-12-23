//! 引数の計算の性質。

use super::range_end;

/// 任意の番地と長さについて、範囲のページは全てのバイトを含み、余りは 1 ページより短い。断るのは、境でない番地と、終わりが
/// 64 ビットを越える範囲ちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn mac_range_is_its_pages() {
    let (at, size): (u64, u64) = (kani::any(), kani::any());
    let last = u128::from(at) + u128::from(size);
    match range_end(at, size) {
        Some(end) => {
            assert!(at % 4096 == 0 && end % 4096 == 0);
            assert!(u128::from(end) >= last && u128::from(end) - last < 4096);
        }
        None => assert!(at % 4096 != 0 || last > u128::from(u64::MAX - 4095)),
    }
}
