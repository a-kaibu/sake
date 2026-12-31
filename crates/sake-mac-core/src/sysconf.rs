//! `sysconf` の答え (macOS 26 Intel、kikizake の組 dynamic)。

/// 知っている名前と値。`_SC_ARG_MAX`・`_SC_CLK_TCK`・`_SC_PAGESIZE`・
/// `_SC_GETPW_R_SIZE_MAX`・`_SC_THREAD_STACK_MIN`。
const KNOWN: [(u64, u64); 5] = [(1, 1 << 20), (3, 100), (29, 4096), (71, 4096), (93, 8192)];
/// 名前の番号の上限。これより大きい番号は、macOS にも無い。
const NAMES: u64 = 200;

/// `sysconf(name)` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 値。
    Value(u64),
    /// 無い名前 (EINVAL)。
    Unknown,
    /// macOS にあるが、答えを確かめていない名前。
    Unmeasured,
}

/// `name` の答え。`name` は `int`。
///
/// # 契約
/// - 後: 確かめた名前は値、200 より大きいか 0 以下なら無い名前、他は確かめていない @test(only_measured_names_answer)
#[must_use]
pub fn answer(name: i32) -> Answer {
    let Ok(name) = u64::try_from(name) else { return Answer::Unknown };
    if name == 0 || name > NAMES {
        return Answer::Unknown;
    }
    match KNOWN.iter().find(|(known, _)| *known == name) {
        Some((_, value)) => Answer::Value(*value),
        None => Answer::Unmeasured,
    }
}

#[cfg(test)]
mod tests;
