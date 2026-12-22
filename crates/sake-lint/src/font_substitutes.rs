//! 規則 `font-substitutes`: 別名の書体を面の寸法のまま置き換えるのは、寸法が同じだと日本語版 Windows で測ったものだけ。
//!
//! 日本語版 Windows の MS Shell Dlg 2 は、行と英字の寸法が Tahoma で、日本語の字だけを MS UI Gothic から引く。sake は寸法まで
//! MS UI Gothic で代え、体験版 4907 の起動メニューが 27 ドット低くなった。面の寸法をそのまま使う置き換え (`Choice::Substituted`) は、
//! guest/fontsubst.ja-golden で別名と面の寸法が全て同じものに限る。寸法が面と違う別名は、測った寸法を持つ `Choice` にする。

use crate::{Repo, Report, Rule};

/// 置き換えの表のあるファイル。
const SYSTEM: &str = "crates/sake/src/win/gdi32/text/system.rs";
/// 表の宣言の頭。
const TABLE: &str = "const SUBSTITUTES_JAPANESE:";
/// 別名を頼んで測った出力。
const GOLDEN: &str = "guest/fontsubst.ja-golden";

/// 出力 `golden` で書体 `name` を頼んだ行ごとの、頼んだ値と、次の行の測った寸法。
fn measured(golden: &str, name: &str) -> std::collections::BTreeMap<String, String> {
    let (asked, answered) = (format!("FONT: LOGICAL={name} "), format!("FACE={name} "));
    let lines: Vec<&str> = golden.lines().collect();
    let pair = |pair: &[&str]| {
        let [font, face] = pair else { return None };
        Some((font.strip_prefix(asked.as_str())?.to_owned(), face.trim_start().strip_prefix(answered.as_str())?.to_owned()))
    };
    lines.windows(2).filter_map(pair).collect()
}

/// 置き換えの表の、面の寸法のまま置き換える別名は、面と同じ寸法だと測ってある。
fn font_substitutes(repo: &Repo, report: &mut Report) {
    let Some((at, table)) = repo.text(SYSTEM).lines().enumerate().find(|(_, line)| line.starts_with(TABLE)) else {
        report.add(SYSTEM, 1, format!("日本語の書体の置き換えの表 ({TABLE}) が無い"));
        return;
    };
    let line = at.saturating_add(1);
    let golden = repo.text(GOLDEN).to_ascii_uppercase();
    let mut entries = 0usize;
    for entry in table.split("(\"").skip(1) {
        entries = entries.saturating_add(1);
        let mut names = entry.split('"');
        let (Some(alias), Some(target)) = (names.next(), names.nth(1)) else { continue };
        let found = measured(&golden, alias);
        if entry.contains("Choice::Substituted") && (found.is_empty() || found != measured(&golden, target)) {
            report.add(SYSTEM, line, format!("{alias}: {GOLDEN} で {target} と同じ寸法だと測っていない別名を、面の寸法のまま置き換えている"));
        }
    }
    if entries == 0 {
        report.add(SYSTEM, line, "日本語の書体の置き換えの表を一行に書いていない (別名を読めない)");
    }
}

/// 自己試験: 寸法が Tahoma の別名を、面の寸法のまま置き換える。
fn shell_font_with_gothic_lines(repo: &mut Repo) {
    repo.edit(SYSTEM, |text| text.replacen("\"MS UI GOTHIC\", Choice::Shell)", "\"MS UI GOTHIC\", Choice::Substituted)", 1));
}

/// 自己試験: 表の名前を変える。
fn renamed_table(repo: &mut Repo) {
    repo.edit(SYSTEM, |text| text.replace("SUBSTITUTES_JAPANESE", "ALIASES_JAPANESE"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "font-substitutes",
    kind: crate::Kind::Structure,
    about: "別名の書体を面の寸法のまま置き換える Choice::Substituted は、guest/fontsubst.ja-golden で別名と面の寸法が同じだと測ったものだけ (寸法が面と違う別名は、測った寸法を持つ Choice にする)",
    check: font_substitutes,
    breaks: &[shell_font_with_gothic_lines, renamed_table],
};
