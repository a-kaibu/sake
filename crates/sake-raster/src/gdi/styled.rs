//! ExtCreatePen の利用者の模様 (PS_USERSTYLE) の長さの並び (guest/gdiwidedash.golden)。
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 並びに置ける長さの数。
pub const USER_RUNS: usize = 16;

/// PS_USERSTYLE の長さの並び。点灯と消灯を交互に数え、奇数の個数なら二周目は点灯と消灯が入れ替わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct UserRuns {
    /// 使う長さの数。模様の無いペンは 0。
    #[save(1)]
    count: u32,
    /// 長さ。`count` より後ろは 0。
    #[save(2)]
    lengths: [u32; USER_RUNS],
}

impl UserRuns {
    /// 模様の無いペンの並び。
    pub const NONE: UserRuns = UserRuns { count: 0, lengths: [0; USER_RUNS] };

    /// ExtCreatePen が受け付ける並び。
    ///
    /// # 契約
    /// - 拒む: 個数が 1 から 16 でないか、符号付きで負の長さがあるか、全部 0 なら `None`
    /// - 後: 渡した長さの並び @test(the_runs_are_the_given_lengths)
    #[must_use]
    ///
    /// 篩型で絞らない: 長さはゲストの値でどの値でも
    pub fn new(given: &[u32]) -> Option<UserRuns> {
        let count = u32::try_from(given.len()).ok()?;
        if given.iter().any(|&length| i32::try_from(length).is_err()) || given.iter().all(|&length| length == 0) {
            return None;
        }
        let mut lengths = [0; USER_RUNS];
        lengths.get_mut(..given.len())?.copy_from_slice(given);
        Some(UserRuns { count, lengths })
    }

    /// 渡した長さの並び。
    ///
    /// # 契約
    /// - 後: 模様の無いペンなら空 @test(the_runs_are_the_given_lengths)
    #[must_use]
    pub fn given(&self) -> &[u32] {
        let mut given: &[u32] = &[];
        if let Some(part) = self.lengths.get(..sake_num::host_len(self.count).min(USER_RUNS)) {
            given = part;
        }
        given
    }

    /// 点灯から始まる一周の長さを `unit` 倍したもの。
    ///
    /// # 契約
    /// - 後: 偶数個。奇数の並びは二度繰り返す @test(an_odd_cycle_is_doubled)
    #[must_use]
    ///
    /// 篩型で絞らない: 倍率はどの値でも (飽和して掛ける)
    pub fn cycle(&self, unit: u64) -> Vec<u64> {
        let once = self.given().iter().map(|&length| u64::from(length).saturating_mul(unit));
        let twice = if self.given().len() % 2 == 1 { self.given().len() } else { 0 };
        once.clone().chain(once.take(twice)).collect()
    }
}
