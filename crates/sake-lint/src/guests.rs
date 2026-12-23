//! ゲストの一覧 (guest/guests.toml): 試験のゲストを足すときに書く唯一の所。
//!
//! sake-testkit の build.rs がここからゲストをビルドして定数を作り、CI の Windows のジョブは
//! `native-guest --list` でここの順に実機で動かす。ゲストの源を一覧に載せ忘れると、ビルドも実機との比較も
//! されずに黙って残る。手で書いた実行ファイルの定数は一覧と二重になる。

use serde::Deserialize;


use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// ゲストの一覧。
pub(crate) const GUESTS_TOML: &str = "guest/guests.toml";
/// 試験のゲストの定数。
const TESTKIT_RS: &str = "crates/sake-testkit/src/lib.rs";

/// 一覧の一つのゲスト (sake-lint が見る欄。欄の全体は sake-testkit の build.rs が確かめる)。
#[derive(Debug, Deserialize)]
pub(crate) struct Guest {
    /// guest/<name>.c。
    pub(crate) name: String,
    /// guest/<name>.golden があり、CI の Windows 実機と比べる。
    #[serde(default)]
    pub(crate) golden: bool,
    /// own の golden を比べる試験のファイルの名前 (既定は `name`)。
    pub(crate) tests: Option<String>,
    /// sake (実ホスト) を動かす ANSI コードページ (無ければ 1252)。
    pub(crate) codepage: Option<u16>,
    /// false なら /SAFESEH:NO で link する。
    #[serde(default = "safeseh_default")]
    pub(crate) safeseh: bool,
    /// golden を crates/sake/tests/<name>.rs が自分で比べる。
    #[serde(default)]
    pub(crate) own: bool,
    #[serde(default)]
    pub(crate) behaviors: Behaviors,
}

/// guests.rs が偽のホストの様々な振る舞いで比べる試験の作り方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Behaviors {
    /// 全ての振る舞い。
    #[default]
    Any,
    /// 命令の速さだけは既定のまま。
    Paced,
    /// 作らない。
    None,
}

/// 資源の宣言の、プロセスの ANSI コードページを日本語にする項目の終わり。
const JAPANESE_MANIFEST: &str = ">ja-JP</activeCodePage>";

/// golden のゲストごとに crates/sake/tests/guests.rs が作る試験。
const SCENARIO_TESTS: [&str; 2] = ["the_default_host_matches_windows", "any_working_host_matches_windows"];
/// その試験の binary。
const SCENARIO_BINARY: &str = "sake::guests";

/// 既定は lld-link の既定の /SAFESEH、振る舞いの性質試験を作る。
const fn safeseh_default() -> bool {
    true
}

/// 一覧の全体。
#[derive(Debug, Deserialize)]
struct List {
    guest: Vec<Spanned<Guest>>,
}

/// 一覧を読む (一覧の順。読めなければ報告して空)。行は各ゲストの見出しの行。
pub(crate) fn listed(repo: &Repo, report: &mut Report) -> Vec<(usize, Guest)> {
    let Some(list) = doc::load::<List>(repo, GUESTS_TOML, report) else { return Vec::new() };
    let lines: Vec<usize> = list.value.guest.iter().map(|entry| list.line(entry)).collect();
    lines.into_iter().zip(list.value.guest.into_iter().map(Spanned::into_inner)).collect()
}

/// guest/ の C の源 (DLL のゲストは guest/<名前>.def を持つ) はどれも一覧にあり、一覧のゲストはどれも源を持ち、
/// sake-testkit は実行ファイルの定数を手で書かない。
pub(crate) fn guests_listed(repo: &Repo, report: &mut Report) {
    let guests = listed(repo, report);
    if guests.is_empty() {
        report.add(GUESTS_TOML, 1, "ゲストが一つも無い");
    }
    let mut seen: Vec<&str> = Vec::new();
    for (at, guest) in &guests {
        if seen.contains(&guest.name.as_str()) {
            report.add(GUESTS_TOML, *at, format!("{} が二度ある", guest.name));
        }
        seen.push(&guest.name);
        if !repo.has(&format!("guest/{}.c", guest.name)) {
            report.add(GUESTS_TOML, *at, format!("guest/{}.c が無い", guest.name));
        }
    }
    for (path, _) in repo.under("guest/", ".c") {
        let Some(name) = path.strip_prefix("guest/").and_then(|name| name.strip_suffix(".c")) else { continue };
        if name.contains('/') || repo.has(&format!("guest/{name}.def")) {
            continue;
        }
        if !seen.contains(&name) {
            report.add(path, 1, format!("{GUESTS_TOML} に無く、ビルドも Windows 実機との比較もされない"));
        }
    }
    // プロセスのコードページを日本語にする宣言 (activeCodePage) を持つ実行ファイルは、Windows では CI でも 932 で動く。
    for (at, guest) in &guests {
        if repo.text(&format!("guest/{}.rc", guest.name)).contains(JAPANESE_MANIFEST) && guest.codepage != Some(932) {
            report.add(GUESTS_TOML, *at, format!("guest/{}.rc がプロセスのコードページを日本語にするのに codepage = 932 でない (Windows と違うコードページで比べる)", guest.name));
        }
    }
    // guests.rs の試験は macro が作るので、ソースからは数えられない。一覧の golden のゲストごとに docs/tests.txt にある。
    let listed: Vec<&str> = repo.text(crate::scope::TESTS_TXT).lines().collect();
    let mut wanted = Vec::new();
    for (at, guest) in &guests {
        let name = &guest.name;
        if guest.golden && !guest.own {
            for test in SCENARIO_TESTS.iter().take(if guest.behaviors == Behaviors::None { 1 } else { 2 }) {
                let id = format!("{SCENARIO_BINARY} {name}::{test}");
                if !listed.contains(&id.as_str()) {
                    report.add(GUESTS_TOML, *at, format!("試験 {id} が {} に無い", crate::scope::TESTS_TXT));
                }
                wanted.push(id);
            }
        }
        // 改行を写し損ねた golden は、同じ文字でも実機の出力と合わない。
        let golden = format!("guest/{name}.golden");
        if guest.golden && repo.text(&format!("guest/{name}.c")).contains(&format!("put(\"{name}: end\\r\\n\")")) && !repo.text(&golden).ends_with("\r\n") {
            report.add(&golden, 1, "終わりの行の改行が、ゲストの書く CR LF でない (実機の出力のバイトのまま置く)");
        }
        // 部品の crate だけで確かめられる golden は、その crate の試験が読む (変異試験がその crate の試験だけで守りを確かめる)。
        let file = format!("/tests/{}.rs", guest.tests.as_ref().unwrap_or(name));
        let needles = [format!("{}_GOLDEN", name.to_ascii_uppercase()), format!("{golden}\"")];
        if guest.own && !repo.under("crates/", ".rs").any(|(path, text)| path.ends_with(&file) && needles.iter().any(|needle| text.contains(needle))) {
            report.add(GUESTS_TOML, *at, format!("own なのに、どの crate の{file} も golden と比べない"));
        }
    }
    // 手で書いた試験の部品 (tests/common/) のモジュールは、ゲストの名前でも macro の作る試験の名前でもない。
    for (at, line) in listed.iter().enumerate() {
        let generated = line.strip_prefix(&format!("{SCENARIO_BINARY} ")).and_then(|name| name.split_once("::")).is_some_and(|(module, test)| seen.contains(&module) || SCENARIO_TESTS.contains(&test));
        if generated && !wanted.iter().any(|id| id == line) {
            report.add(crate::scope::TESTS_TXT, at.saturating_add(1), format!("{GUESTS_TOML} の golden のゲスト (own でない) の試験でない"));
        }
    }
    for (at, line) in repo.text(TESTKIT_RS).lines().enumerate() {
        if line.contains(".exe\"))") {
            report.add(TESTKIT_RS, at.saturating_add(1), format!("ゲストの実行ファイルの定数を手で書いている ({GUESTS_TOML} から build.rs が作る)"));
        }
    }
}

/// 規則 guests-listed と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guests-listed",
    kind: crate::Kind::Ledger,
    about: "guest/ のゲストの源はどれも guest/guests.toml にあり (ビルドと Windows 実機の比較の唯一の出所)、golden のゲストの試験 (guests.rs が作る、own なら自分の試験) が docs/tests.txt にあり、プロセスのコードページを日本語にするゲストは codepage = 932 で、golden の改行はゲストの書いたままで、sake-testkit は実行ファイルの定数を手で書かない",
    check: guests_listed,
    breaks: &[
        |repo| repo.append("guest/unlisted.c", "void entry(void) {}"),
        |repo| repo.append(GUESTS_TOML, "[[guest]]\nname = \"missing\"\nabout = \"x\""),
        |repo| repo.append(GUESTS_TOML, "[[guest]]\nname = \"tls\"\nabout = \"x\""),
        |repo| repo.edit(crate::scope::TESTS_TXT, |text| text.replacen("sake::guests accel::the_default_host_matches_windows\n", "", 1)),
        |repo| repo.edit(GUESTS_TOML, |text| text.replacen("name = \"accel\"\n", "name = \"accel\"\nown = true\n", 1)),
        |repo| repo.edit("crates/sake/tests/strfold.rs", |text| text.replace("STRFOLD3_GOLDEN", "STRFOLD2_GOLDEN")),
        |repo| repo.edit(crate::scope::TESTS_TXT, |text| text.replacen("sake::guests accel::the_default_host_matches_windows\n", "sake::guests accel::the_default_host_matches_windows\nsake::guests accel::other\n", 1)),
        |repo| repo.edit(GUESTS_TOML, |text| text.replacen("codepage = 932\n", "", 1)),
        |repo| repo.edit("guest/d3d8fill.golden", |text| text.replace("\r\n", "\n")),
        |repo| repo.append(TESTKIT_RS, "pub const OTHER: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/other.exe\"));"),
    ],
};
