//! `sysconf` の答え (macOS 26 Intel、kikizake の mac/objc/limits.m)。

/// 値のある名前と値。`_SC_NPROCESSORS_CONF`(57)・`_SC_NPROCESSORS_ONLN`(58) は、動かす CPU の数 (一つ)。
const KNOWN: [(u64, u64); 72] = [
    (1, 1 << 20), (2, 2088), (3, 100), (4, 16), (6, 200_112), (7, 1), (8, 200_112), (9, 99),
    (10, 2048), (11, 99), (12, 1000), (13, 2), (14, 32), (15, 2048), (16, 255), (17, 200_112), (18, 200_112),
    (19, 200_112), (20, 200_112), (22, 200_112), (23, 200_112), (24, 200_112), (25, 200_112),
    (27, 255), (29, 4096), (32, 200_112), (38, 200_112), (42, 90), (43, 90), (47, 200_112), (49, 87381),
    (50, 32767), (56, 1024), (57, 1), (58, 1), (69, 4096), (70, 4096), (71, 4096), (72, 255), (73, 255),
    (76, 200_112), (77, 200_112), (78, 200_112), (79, 200_112), (82, 200_112), (83, 200_112), (85, 4), (86, 512),
    (90, 200_112), (91, 200_112), (93, 8192), (96, 200_112), (101, 255), (105, 1), (106, 1), (107, 2_147_483_647),
    (108, 1), (109, 1), (113, 1), (115, 1), (116, 600), (118, 200_112), (120, 32), (121, 4), (124, 1),
    (125, 1), (126, 4), (127, 30), (128, 8), (129, 8), (130, 32), (131, 128),
];
/// 名前の番号の上限。これより大きい番号は、macOS にも無い。
const NAMES: u64 = 200;
/// `_SC_PHYS_PAGES`。機械の大きさで変わる。
const PHYSICAL_PAGES: u64 = 200;

/// `sysconf(name)` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 値。
    Value(u64),
    /// 開いておける記述子の数 (`_SC_OPEN_MAX`・`_SC_STREAM_MAX`)。プロセスの持つ上限で変わる。
    OpenFiles,
    /// 上限の無い名前 (-1 で、errno は変えない)。
    Unlimited,
    /// 無い名前 (EINVAL)。
    Unknown,
    /// macOS にあるが、機械で答えが変わる名前。
    Unmeasured,
}

/// `name` の答え。`name` は `int`。
///
/// # 契約
/// - 後: macOS の記録にある名前は、その値・上限なし・無い名前のどれか @test(answers_as_recorded)
#[must_use]
pub fn answer(name: i32) -> Answer {
    let Ok(name) = u64::try_from(name) else { return Answer::Unknown };
    // (53-55・117・132-199 は、名前のある範囲の中の無い名前)
    if name == 0 || name > NAMES || matches!(name, 53..=55 | 117 | 132..=199) {
        return Answer::Unknown;
    }
    if matches!(name, 5 | 26) {
        return Answer::OpenFiles;
    }
    match KNOWN.iter().find(|(known, _)| *known == name) {
        Some((_, value)) => Answer::Value(*value),
        None => {
            if name == PHYSICAL_PAGES {
                Answer::Unmeasured
            } else {
                Answer::Unlimited
            }
        }
    }
}

#[cfg(test)]
mod tests;
