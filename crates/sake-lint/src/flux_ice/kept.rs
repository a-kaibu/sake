//! 繰り返しの中で、まだ無いときだけ組か構造体を入れる (`if found.is_none() && tag == TAG { found = Some((base, size)); }`): infer.rs が
//! 「impossible case reached」で止まった (塊の初めの部分を選ぶ、d3d12/root/rts0.rs)。見つけたものを Vec に積み、後で初めのものを取る。

use super::chains::variable;
use crate::{Repo, Report};

pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for at in kept_first(lines) {
        report.add(path, at.saturating_add(1), "まだ無いときだけ組か構造体を同じ変数へ入れると Flux が ICE で止まる (impossible case reached。Vec に積み、後で初めのものを取る)");
    }
}

/// まだ無いときだけ同じ変数へ組か構造体を入れる行の番号。
///
/// # 契約
/// - 後: 「if 名前.is_none()」の行のうち、次の行が「名前 = Some((」か「名前 = Some(大文字」で始まるものの番号 (0 始まり)
fn kept_first(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((name, _)) = line.split_once("if ").and_then(|(_, rest)| rest.split_once(".is_none()")) else { continue };
        let next = lines.get(at.saturating_add(1)).map_or("", |next| next.trim_start());
        let first = next.strip_prefix(name).and_then(|rest| rest.strip_prefix(" = Some(")).and_then(|rest| rest.bytes().next());
        if variable(name) && first.is_some_and(|byte| byte == b'(' || byte.is_ascii_uppercase()) {
            found.push(at);
        }
    }
    found
}

const KEPT: &str = "
fn broken(rows: &[(u32, u32)], tag: u32) -> Option<(u32, u32)> {
    let mut found = None;
    for (name, size) in rows {
        if found.is_none() && *name == tag {
            found = Some((*name, *size));
        }
    }
    found
}
";

/// 自己試験: 初めの部分を、まだ無いときだけ覚える (PR #280 の flux の失敗)。
pub(super) fn broken(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d12/root/rts0.rs", KEPT);
}

#[cfg(test)]
mod tests {
    use super::{KEPT, check};
    use crate::Report;

    #[test]
    fn a_pair_kept_only_the_first_time_is_found() {
        let found = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", &text.lines().collect::<Vec<_>>(), &mut report);
            report.findings.len()
        };
        assert_eq!(found(KEPT), 1);
        assert_eq!(found(&KEPT.replace("Some((*name, *size))", "Some(Part { name: *name })")), 1);
        // 無いときに整数を入れる形、いつも入れ直す形。
        assert_eq!(found(&KEPT.replace("Some((*name, *size))", "Some(*size)")), 0);
        assert_eq!(found(&KEPT.replace("found.is_none() && ", "")), 0);
    }
}
