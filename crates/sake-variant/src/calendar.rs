//! グレゴリオ暦の日の数と年月日。FILETIME の起点 (1601 年 1 月 1 日) から数える。

/// 1 日の秒の数。
pub const DAY_SECONDS: u64 = 86_400;

/// 400 年 (グレゴリオ暦の一巡り) の日の数。
const DAYS_400: u64 = 146_097;

/// 100 年 (400 で割り切れない年から始まる) の日の数。
const DAYS_100: u64 = 36_524;

/// 4 年 (閏年から始まる) の日の数。
const DAYS_4: u64 = 1_461;

/// 平年の各月の日の数。
const MONTH_DAYS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// 1601 年 1 月 1 日からの日の数を (年、月 (1 から)、日 (1 から)) にする。
///
/// # 契約
/// - 後: グレゴリオ暦の (年、月、日) @test(sake::guests clock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 日数はどの値でも (年月日の範囲は除算と剰余の連鎖で Flux は追えない)
#[must_use]
pub fn civil(days: u64) -> (u64, u64, u64) {
    let (cycles, rest) = (days / DAYS_400, days % DAYS_400);
    // 400 年の最後の日 (閏年の 12 月 31 日) は 4 つ目の 100 年に入る。
    let centuries = (rest / DAYS_100).min(3);
    let rest = rest.saturating_sub(centuries.saturating_mul(DAYS_100));
    let (quads, rest) = (rest / DAYS_4, rest % DAYS_4);
    let years = (rest / 365).min(3);
    let mut day = rest.saturating_sub(years.saturating_mul(365));
    let year = 1601u64
        .saturating_add(cycles.saturating_mul(400))
        .saturating_add(centuries.saturating_mul(100))
        .saturating_add(quads.saturating_mul(4))
        .saturating_add(years);
    let mut month = 1u64;
    while month < 12 {
        let length = month_length(Month { year, month });
        if day < length {
            break;
        }
        day = day.saturating_sub(length);
        month = month.saturating_add(1);
    }
    (year, month, day.saturating_add(1))
}

/// グレゴリオ暦の閏年か。
///
/// # 契約
/// - 後: 4 で割り切れ 100 で割り切れないか、400 で割り切れれば真 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年はどの値でも (剰余で決めるだけ)
#[must_use]
pub const fn leap(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// 暦の月。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    /// 年。
    pub year: u64,
    /// 月 (1 から 12)。
    pub month: u64,
}

/// 月の日の数。
///
/// # 契約
/// - 後: 平年の表の日の数 (閏年の 2 月は 29)。0 と 12 を超える月は 0 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年月はどの値でも (表と剰余で決めるだけ)
#[must_use]
pub fn month_length(Month { year, month }: Month) -> u64 {
    let Some(&length) = month.checked_sub(1).and_then(|index| usize::try_from(index).ok()).and_then(|index| MONTH_DAYS.get(index)) else {
        return 0;
    };
    if month == 2 && leap(year) { 29 } else { length }
}
