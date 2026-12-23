//! 取り出したものを map で写す形のうち、Flux が projections.rs の「impossible case reached」で止まるもの (PR #377):
//!
//! - 表から取り除いた組に、組の形の閉包の map を続ける (`askers.extract_if(.., |_, asker| ..).map(|(ticket, _)| ticket)`、
//!   終わったスレッドの呼び出し、kernel32/pipe.rs)。for 文で集めて retain で除く。
//! - スライスを閉包で分けた部分を、スライスの方法で写す (`text.split(|unit| ..).map(<[u16]>::to_vec)`、パイプの名前の部分、
//!   kernel32/pipe/names.rs)。部分を積む for 文で分ける。

use crate::{Repo, Report};

/// 取り出す所と、写す所と、止まる理由。
const SHAPES: [(&str, &str, &str); 2] = [
    (".extract_if(", ").map(|(", "表から取り除いた組に組の形の閉包の map を続けると Flux が ICE で止まる (impossible case reached。for 文で集めて retain で除く)"),
    (".split(|", ").map(<[", "閉包で分けたスライスの部分をスライスの方法で写すと Flux が ICE で止まる (impossible case reached。部分を積む for 文で分ける)"),
];

/// `lines` に、この節の形があれば報告する。
///
/// # 契約
/// - 後: 止まる形の行ごとに一つの違反を足す @test(each_shape_is_found_once)
/// - 変える: report
pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for (at, line) in lines.iter().enumerate() {
        for (taken, mapped, why) in SHAPES {
            if line.split_once(taken).is_some_and(|(_, rest)| rest.contains(mapped)) {
                report.add(path, at.saturating_add(1), why);
            }
        }
    }
}

const EXTRACTED: &str = "
fn broken(askers: &mut BTreeMap<u32, u32>, thread: u32) -> Vec<u32> {
    askers.extract_if(.., |_, asker| *asker == thread).map(|(ticket, _)| ticket).collect()
}
";

const PARTED: &str = "
fn broken(text: &[u16]) -> Vec<Vec<u16>> {
    text.split(|unit| *unit == 47).map(<[u16]>::to_vec).collect()
}
";

/// 自己試験: 終わったスレッドの呼び出しを、表から取り除いて写す。
pub(super) fn extracted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", EXTRACTED);
}

/// 自己試験: 名前を区切りで分けて写す。
pub(super) fn parted(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/api.rs", PARTED);
}

#[cfg(test)]
mod tests {
    use super::{EXTRACTED, PARTED, check};
    use crate::Report;

    #[test]
    fn each_shape_is_found_once() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", &text.lines().collect::<Vec<_>>(), &mut report);
            report.findings.len()
        };
        for broken in [EXTRACTED, PARTED] {
            assert_eq!(count(broken), 1, "{broken}");
        }
        assert_eq!(count(&EXTRACTED.replace(".map(|(ticket, _)| ticket).collect()", ".count()")), 0);
        assert_eq!(count(&PARTED.replace(".map(<[u16]>::to_vec).collect()", ".count()")), 0);
    }
}
