//! 列を読まない時間から応えないかを決める規則の証明。

use kome::Instant;

use super::Read;

/// 任意の時刻に読んだ列: 5 秒までは応え、待っている間はいつまでも応え、過ぎれば応えない。境界を出ない読みがありえた間は、
/// その終わりから 5 秒を過ぎるまで分からないと答え、過ぎれば応えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_hung_after_five_seconds() {
    const LIMIT: u64 = 5_000_000_000;
    let [at, until, now]: [u64; 3] = kani::any();
    kani::assume(at <= until && until <= now && until - at <= 4_000_000_000_000_000);
    let mut read = Read::at(Instant::from_nanos(at));
    assert_eq!(read.hung(Instant::from_nanos(now)), Some(now - at > LIMIT));
    let mut waiting = read;
    waiting.wait();
    assert_eq!(waiting.hung(Instant::from_nanos(now)), Some(false));
    read.skimmed_until(Instant::from_nanos(until));
    match read.hung(Instant::from_nanos(now)) {
        Some(true) => assert!(now - until > LIMIT),
        Some(false) => assert!(now - at <= LIMIT),
        None => assert!(now - at > LIMIT && now - until <= LIMIT + 1_000_000),
    }
}
