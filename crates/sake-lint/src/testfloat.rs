//! x87 の 80 ビットの演算 (crates/sake-cpu/src/f80.rs と f80/convert.rs) は、どれも Berkeley TestFloat の試験
//! (checks/testfloat) と比べ、CI がその試験を動かす。
//!
//! 丸め・例外のフラグ・NaN の規則は、手で書いた期待値では網羅できない。TestFloat と比べない演算を
//! 足すか、CI から試験を外すと、丸めの誤りが黙って入る。

use crate::{Repo, Report, Rule};

const F80: &str = "crates/sake-cpu/src/f80.rs";
/// 変換の演算 (f80 の子のモジュール)。
const CONVERT: &str = "crates/sake-cpu/src/f80/convert.rs";
const CHECK: &str = "checks/testfloat/tests/testfloat.rs";
const CI: &str = ".github/workflows/ci.yml";
/// CI が試験を動かす行。
const RUN: &str = "cargo test --release --locked --manifest-path checks/testfloat/Cargo.toml";

/// `impl F80` の公開の演算 (丸めるか例外を起こすもの) の名前。
fn operations(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("impl F80 {") {
            inside = true;
        } else if line.starts_with('}') {
            inside = false;
        }
        let Some(rest) = line.trim_start().strip_prefix("pub fn ").filter(|_| inside) else { continue };
        let Some((name, signature)) = rest.split_once('(') else { continue };
        if signature.contains("Rounded") || signature.contains("Exceptions") {
            names.push(name.to_owned());
        }
    }
    names
}

/// f80 の演算は全て TestFloat と比べ、CI がその比較を動かす。
pub fn testfloat_covers(repo: &Repo, report: &mut Report) {
    let check = repo.text(CHECK);
    let names: Vec<String> = [F80, CONVERT].iter().flat_map(|path| operations(repo.text(path))).collect();
    if names.is_empty() {
        report.add(F80, 1, "`impl F80` の演算が見つからない (この規則の読み方を直す)");
    }
    for name in names {
        // 呼び出しか、比べる関数へ渡す関数の名前。
        if ![format!(".{name}("), format!("F80::{name}("), format!("F80::{name},")].iter().any(|used| check.contains(used)) {
            report.add(F80, 1, format!("`F80::{name}` を {CHECK} が TestFloat と比べていない"));
        }
    }
    if !repo.text(CI).contains(RUN) {
        report.add(CI, 1, format!("CI が TestFloat の比較を動かしていない (`{RUN}` が無い)"));
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [unchecked_sqrt, unchecked_store, no_job];

/// 自己試験: 平方根を TestFloat と比べない。
fn unchecked_sqrt(repo: &mut Repo) {
    repo.edit(CHECK, |text| text.replace(&[".sq", "rt("].concat(), ".root("));
}

/// 自己試験: 下位桁あふれを隠さない FST m32 を比べない。
fn unchecked_store(repo: &mut Repo) {
    repo.edit(CHECK, |text| text.replace("F80::store_f32,", "|a, control| other(a, control),"));
}

/// 自己試験: CI から外す。
fn no_job(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(RUN, "true"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "testfloat-covers",
    kind: crate::Kind::Ledger,
    about: "x87 の 80 ビットの演算は全て Berkeley TestFloat の試験と比べ、CI がその比較を動かす",
    check: testfloat_covers,
    breaks: &BREAKS,
};
