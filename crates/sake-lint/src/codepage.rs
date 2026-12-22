//! コードページの変換の表は、Windows 実機の出力 (guest/cp932.golden) から build.rs が作る。手で書いた
//! 表や、他の資料 (WHATWG の Shift_JIS の表など) から作った表を製品に入れると、実機と違う文字が
//! 黙って混ざる (WHATWG は変換できない列を U+FFFD にし、私用領域を変換しない)。
//!
//! - 変換の所 (crates/sake/src/win/kernel32/codepage/) は、表を `OUT_DIR` の生成物から取り込む。
//! - build.rs は guest/cp932.golden から表を作り、golden をビルドの識別のハッシュに含める。
//! - 製品のコードは、表の名前 (`SINGLE`・`ENCODE`・`COMPOSITE`・`PAGES`・`CP932_INFO`) の static を
//!   自分で定めない。encoding_rs を製品の依存にしない (試験だけが使う)。
//! - 1252 (`CodePage::Western`) のバイトと文字は codepage/western.rs の表 (`western`・`western_unit`) で変え、ASCII
//!   だけを通す変換を所々に書かない (根の一覧に `naïve_é.exe` があるだけで FindFirstFileA が止まった)。

use crate::{Repo, Report, Rule};

/// 932 の変換。
const CP932_RS: &str = "crates/sake/src/win/kernel32/codepage/cp932.rs";
/// コードページの関数。
const CODEPAGE_RS: &str = "crates/sake/src/win/kernel32/codepage/mod.rs";
/// 表を作る build script。
const BUILD_RS: &str = "crates/sake/build.rs";
/// sake の依存。
const SAKE_TOML: &str = "crates/sake/Cargo.toml";
/// 製品のコード。
const SAKE_SRC: &str = "crates/sake/src/";

/// 表の名前。
const TABLES: [&str; 5] = ["SINGLE", "ENCODE", "COMPOSITE", "PAGES", "CP932_INFO"];

/// 表は実機の出力から作り、製品のコードに手で書かない。
pub(crate) fn codepage_measured(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in [
        (CP932_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/cp932_table.rs\"));", "932 の変換の表を build.rs の生成物から取り込んでいない"),
        (CODEPAGE_RS, "include!(concat!(env!(\"OUT_DIR\"), \"/pages_table.rs\"));", "コードページの表を build.rs の生成物から取り込んでいない"),
        (BUILD_RS, "let golden = root.join(\"guest/cp932.golden\");", "build.rs が表を guest/cp932.golden から作っていない"),
        (BUILD_RS, "cp932::generate(&measured)", "build.rs が golden から 932 の変換の表を作っていない"),
        (BUILD_RS, "cp932::pages(&measured)", "build.rs が golden からコードページの表を作っていない"),
        (BUILD_RS, "root.join(\"Cargo.lock\"), golden,", "golden をビルドの識別のハッシュに含めていない (表が変わっても記録の再生を断らない)"),
    ] {
        if !repo.text(path).contains(needle) {
            report.add(path, 1, why);
        }
    }
    for (path, text) in repo.under(SAKE_SRC, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let code = line.trim_start().trim_start_matches("pub(super) ").trim_start_matches("pub(crate) ").trim_start_matches("pub ");
            if TABLES.iter().any(|name| code.starts_with(&format!("static {name}:"))) {
                report.add(path, at.saturating_add(1), "コードページの表を手で書いている: 表は guest/cp932.golden から build.rs が作る");
            }
            if path != CODEPAGE_RS && code.contains("CodePage::Western") && code.contains("is_ascii") && !code.starts_with("//") {
                report.add(path, at.saturating_add(1), "1252 を ASCII だけで変えている: codepage の表 (`western`・`western_unit`) を使う");
            }
            if code.contains("encoding_rs") && !code.starts_with("//") {
                report.add(path, at.saturating_add(1), "製品のコードが encoding_rs を使っている: 変換は Windows 実機の表で行う");
            }
        }
    }
    let manifest = repo.text(SAKE_TOML);
    let product = manifest.split("[dev-dependencies]").next().unwrap_or(manifest);
    if product.contains("encoding_rs") {
        report.add(SAKE_TOML, 1, "encoding_rs を製品の依存にしている: 試験 (dev-dependencies) だけが使う");
    }
}

/// 規則 codepage-measured と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "codepage-measured",
    kind: crate::Kind::Structure,
    about: "コードページの変換の表は Windows 実機の出力 (guest/cp932.golden) から build.rs が作り、製品のコードに手で書かず、encoding_rs を製品で使わない。1252 は codepage の表で変え、ASCII だけを通さない",
    check: codepage_measured,
    breaks: &[
        |repo| repo.edit(CP932_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/cp932_table.rs\"));", "")),
        |repo| repo.edit(BUILD_RS, |text| text.replace("root.join(\"Cargo.lock\"), golden,", "root.join(\"Cargo.lock\"),")),
        |repo| repo.append(CODEPAGE_RS, "static PAGES: [(u32, Option<PageInfo>); 0] = [];"),
        |repo| repo.append(CP932_RS, "fn whatwg(bytes: &[u8]) -> bool { encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes).1 }"),
        |repo| repo.append("crates/sake/src/win/kernel32/path.rs", "fn plain(name: &[u8], code_page: CodePage) -> bool { matches!(code_page, CodePage::Western if name.is_ascii()) }"),
        |repo| repo.edit(SAKE_TOML, |text| text.replacen("sake-meter.workspace = true\n", "sake-meter.workspace = true\nencoding_rs.workspace = true\n", 1)),
    ],
};
