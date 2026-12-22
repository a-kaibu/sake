//! Win32 の関数の引数と構造体の幅の表 (crates/sake-win64/src/types/win32.tsv) は、型情報から作ったままで、並びをヘッダと照らし続ける。
//!
//! 表は手で直せる文字のファイルなので、CI が作り直して比べないと、位置の書き誤りが x64 のアプリの壊れた構造体として初めて見える。

use crate::{Repo, Report, Rule};

const CI: &str = ".github/workflows/ci.yml";
/// CI が表を作り直して比べ、並びをヘッダと照らす行。
const RUN: &str = "sh checks/win32-types/build.sh check";
const KNOWN: &str = "checks/win32-types/headers-known.txt";
/// ヘッダとの違いと、ヘッダに無い名前の数の上限 (減らす一方)。
const KNOWN_ROWS: usize = 60;

/// CI が表を確かめ、ヘッダとの違いは理由があり増えない。
fn win32_types(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains(RUN) {
        report.add(CI, 1, format!("CI が Win32 の型の表を確かめていない (`{RUN}` が無い)"));
    }
    let mut rows = 0_usize;
    for (at, line) in repo.text(KNOWN).lines().enumerate().filter(|(_, line)| !line.is_empty() && !line.starts_with('#')) {
        rows = rows.saturating_add(1);
        if line.starts_with("differs ") && line.split_whitespace().nth(2).is_none() {
            report.add(KNOWN, at.saturating_add(1), "ヘッダとの違いに理由が無い");
        }
    }
    if rows > KNOWN_ROWS {
        report.add(KNOWN, 1, format!("ヘッダとの違いが {rows} 件ある (上限 {KNOWN_ROWS})"));
    }
}

/// 規則 win32-types と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "win32-types",
    kind: crate::Kind::Ledger,
    about: "Win32 の型の幅の表は CI が型情報から作り直して比べ、並びを mingw-w64 のヘッダと照らす。違いは理由を持ち、増やさない",
    check: win32_types,
    breaks: &[
        |repo| repo.edit(CI, |text| text.replace(RUN, "true")),
        |repo| repo.append(KNOWN, "differs POINT\n"),
        |repo| repo.append(KNOWN, "absent POINT.z\n"),
    ],
};
