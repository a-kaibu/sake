//! 規則 `cpu-approximation`: 逆数の近似の命令 (RCPSS・RSQRTSS) で答えが決まる関数の答えの語を、ゲストの golden に書かない。
//!
//! 近似の値は CPU の製造元ごとに違う (CI の Windows は AMD、sake は Intel の表)。d3dx9 の正規化や逆行列の答えをそのまま golden に
//! 書くと、CI の機械が変わるだけで三者一致が壊れ、sake を AMD に合わせて直す誤った修正を誘う。台帳 docs/apis.toml で
//! dxnear.golden が確かめる関数がこの種類で、それを名前で呼ぶゲストは、同じ CPU の近似の命令で規則を計算して照らす。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

const APIS: &str = "docs/apis.toml";
/// 近似を使う関数の「確かめた所」の書き出し。
const NEAR: &str = "dxnear.golden: ";
/// ゲストが照らすために使う、近似の命令。
const APPROXIMATIONS: [&str; 2] = ["rcpss", "rsqrtss"];

fn cpu_approximation(repo: &Repo, report: &mut Report) {
    let ledger = crate::apis::ledger(repo, report);
    let near = ledger.iter().filter(|(_, api)| api.verified.iter().flatten().any(|golden| golden.starts_with(NEAR)));
    let names: BTreeSet<&str> = near.map(|(_, api)| api.name.as_str()).collect();
    if names.is_empty() {
        report.add(APIS, 1, "dxnear.golden が確かめる関数が台帳に無い (近似の命令を使う関数を見分けられない)");
    }
    for (path, text) in repo.under("guest/", ".c") {
        if APPROXIMATIONS.iter().all(|instruction| text.contains(instruction)) {
            continue;
        }
        for (index, line) in text.lines().enumerate() {
            if let Some(name) = names.iter().find(|name| line.contains(&format!("\"{name}\""))) {
                report.add(path, index.saturating_add(1), format!("{name} の答えは CPU の逆数の近似で変わる: guest/dxnear.c のように、同じ CPU の RCPSS・RSQRTSS で規則を計算して照らす"));
            }
        }
    }
}

/// 規則 cpu-approximation と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "cpu-approximation",
    kind: crate::Kind::Structure,
    about: "逆数の近似の命令で答えが決まる関数を呼ぶゲストは、同じ CPU の RCPSS・RSQRTSS で規則を計算して照らし、答えの語を golden に書かない",
    check: cpu_approximation,
    breaks: &[
        // 答えの語をそのまま書くゲストに、近似を使う関数を足す。
        |repo| repo.append("guest/dxmath.c", "static const char *const more = \"D3DXVec3Normalize\";\n"),
        // 照らす計算を無くす。
        |repo| repo.edit("guest/dxnear.c", |text| text.replace("rsqrtss", "sqrtss")),
        // 台帳から見分ける印を無くす。
        |repo| repo.edit(APIS, |text| text.replace("dxnear.golden: ", "dxmath.golden: ")),
    ],
};
