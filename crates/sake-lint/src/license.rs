//! ライセンス: リポジトリ全体を PolyForm Noncommercial License 1.0.0 にする約束。
//!
//! - 根の LICENSE は、Required Notice の行と、polyformproject.org が公開した 1.0.0 の本文そのまま
//!   (一字でも変えると別の条件になる)。本文は長さと FNV-1a (64 ビット) で照合する。
//! - LICENSE の他に、ライセンスの文のファイル (LICENSE-MIT・COPYING など) を置かない。
//! - 全ての Cargo.toml の `license` は SPDX の `PolyForm-Noncommercial-1.0.0`。`license.workspace = true` は
//!   ワークスペースの members だけが使える (外のクレートは根の値を継がず、表記が抜ける)。`license-file` は書かない。
//! - README.md は LICENSE へ繋いでライセンスの名前を書く。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report};

/// ライセンスの文。
const LICENSE: &str = "LICENSE";
/// 説明。
const README: &str = "README.md";
/// 根のマニフェスト。
const ROOT_MANIFEST: &str = "Cargo.toml";
/// SPDX の識別子。
const SPDX: &str = "PolyForm-Noncommercial-1.0.0";
/// LICENSE の一行目 (Required Notice)。
const NOTICE: &str = "Required Notice: Copyright 2026 菰樽 (https://github.com/a-kaibu/sake)";
/// 本文の一行目。
const TITLE: &str = "# PolyForm Noncommercial License 1.0.0\n";
/// 本文のバイト数。
const BODY_LEN: usize = 4563;
/// 本文の FNV-1a (64 ビット)。
const BODY_FNV: u64 = 0xcf71_f592_48dd_cd09;
/// README.md に書く、LICENSE への繋ぎ。
const README_LINK: &str = "[PolyForm Noncommercial License 1.0.0](LICENSE)";
/// ライセンスの文のファイルの名前の始まり (大文字小文字を区別しない)。
const LICENSE_NAMES: [&str; 4] = ["license", "licence", "copying", "unlicense"];
/// ライセンスの文に使う拡張子 (拡張子の無いものも含める)。コード (license.rs など) は文ではない。
const TEXT_EXTENSIONS: [&str; 4] = ["txt", "md", "markdown", "rst"];

/// FNV-1a (64 ビット)。
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// マニフェストのうち、この規則が読む所。
#[derive(Deserialize)]
struct Manifest {
    package: Option<Package>,
    workspace: Option<Workspace>,
}

/// `[package]`。
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Package {
    license: Option<Spanned<License>>,
    license_file: Option<Spanned<String>>,
}

/// `license` の書き方。
#[derive(Deserialize)]
#[serde(untagged)]
enum License {
    /// `license = "..."`。
    Named(String),
    /// `license.workspace = true`。
    Inherited { workspace: bool },
}

/// `[workspace]`。
#[derive(Deserialize)]
struct Workspace {
    members: Option<Vec<String>>,
    package: Option<WorkspacePackage>,
}

/// `[workspace.package]`。
#[derive(Deserialize)]
struct WorkspacePackage {
    license: Option<Spanned<String>>,
}

/// `text` の中で `line` と同じ行がある所 (1 始まり)。無ければ 1。
fn line_of(text: &str, line: &str) -> usize {
    text.lines().position(|each| each.trim() == line).map_or(1, |at| at.saturating_add(1))
}

/// ファイル名 (パスの最後) がライセンスの文の名前か。
fn is_license_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let textual = name.rsplit_once('.').is_none_or(|(_, extension)| TEXT_EXTENSIONS.contains(&extension));
    textual && LICENSE_NAMES.iter().any(|start| name.starts_with(start))
}

/// LICENSE が Required Notice と 1.0.0 の本文そのものか。
fn license_text(repo: &Repo, report: &mut Report) {
    if !repo.has(LICENSE) {
        report.add(LICENSE, 1, "LICENSE が無い: Required Notice の行と PolyForm Noncommercial License 1.0.0 の本文を置く");
        return;
    }
    let text = repo.text(LICENSE).replace("\r\n", "\n");
    let Some(body) = text.strip_prefix(NOTICE).and_then(|rest| rest.strip_prefix("\n\n")) else {
        report.add(LICENSE, 1, format!("一行目が `{NOTICE}` で、その次が空行でない"));
        return;
    };
    if !body.starts_with(TITLE) || body.len() != BODY_LEN || fnv(body.as_bytes()) != BODY_FNV {
        report.add(LICENSE, 3, "本文が polyformproject.org の PolyForm Noncommercial License 1.0.0 と違う (公式の本文を一字も変えずに置く)");
    }
}

/// LICENSE の他にライセンスの文のファイルが無いか。
fn other_license_files(repo: &Repo, report: &mut Report) {
    for (path, _) in repo.under("", "") {
        if path != LICENSE && is_license_name(path) {
            report.add(path, 1, "LICENSE の他のライセンスの文を置かない (PolyForm Noncommercial License 1.0.0 だけにする)");
        }
    }
}

/// `members` の項 `member` が crate の場所 `dir` を指すか。`crates/*` はその下の全て。
fn is_member(member: &str, dir: &str) -> bool {
    member == dir || member.strip_suffix("/*").is_some_and(|parent| dir.rsplit_once('/').is_some_and(|(up, _)| up == parent))
}

/// 全ての Cargo.toml の `license` が SPDX の識別子か、members が根から継ぐか。
fn manifests(repo: &Repo, report: &mut Report) {
    let Some(root) = doc::load::<Manifest>(repo, ROOT_MANIFEST, report) else { return };
    let workspace = root.value.workspace.as_ref();
    match workspace.and_then(|workspace| workspace.package.as_ref()).and_then(|package| package.license.as_ref()) {
        Some(license) if license.get_ref() == SPDX => {}
        Some(license) => report.add(ROOT_MANIFEST, root.line(license), format!("[workspace.package] の license が `{SPDX}` でない")),
        None => report.add(ROOT_MANIFEST, line_of(repo.text(ROOT_MANIFEST), "[workspace.package]"), format!("[workspace.package] に license = \"{SPDX}\" が無い")),
    }
    let members: Vec<String> = workspace.and_then(|workspace| workspace.members.clone()).unwrap_or_default();
    let paths: Vec<&str> = repo.under("", "Cargo.toml").map(|(path, _)| path).filter(|path| *path == ROOT_MANIFEST || path.ends_with("/Cargo.toml")).collect();
    for path in paths {
        let Some(manifest) = doc::load::<Manifest>(repo, path, report) else { continue };
        let Some(package) = &manifest.value.package else { continue };
        let header = line_of(repo.text(path), "[package]");
        if let Some(file) = &package.license_file {
            report.add(path, manifest.line(file), "license-file を書かない (license に SPDX の識別子を書く)");
        }
        let dir = path.strip_suffix("/Cargo.toml").unwrap_or("");
        match package.license.as_ref() {
            None => report.add(path, header, format!("[package] に license = \"{SPDX}\" が無い")),
            Some(license) => match license.get_ref() {
                License::Named(name) if name == SPDX => {}
                License::Named(_) => report.add(path, manifest.line(license), format!("license が `{SPDX}` でない")),
                License::Inherited { workspace: true } if members.iter().any(|member| is_member(member, dir)) => {}
                License::Inherited { workspace: true } => {
                    report.add(path, manifest.line(license), format!("ワークスペースの members でないクレートは license を継げない: license = \"{SPDX}\" と書く"));
                }
                License::Inherited { workspace: false } => report.add(path, manifest.line(license), format!("license.workspace = false: license = \"{SPDX}\" と書く")),
            },
        }
    }
}

/// README.md が LICENSE へ繋ぐ。
fn readme(repo: &Repo, report: &mut Report) {
    if !repo.text(README).contains(README_LINK) {
        report.add(README, 1, format!("ライセンスの表記 `{README_LINK}` が無い"));
    }
}

/// リポジトリ全体が PolyForm Noncommercial License 1.0.0 である。
pub(crate) fn polyform_noncommercial(repo: &Repo, report: &mut Report) {
    license_text(repo, report);
    other_license_files(repo, report);
    manifests(repo, report);
    readme(repo, report);
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_changed_text_another_license_and_a_wrong_manifest_are_found() {
        let real = include_str!("../../../LICENSE");
        let root = "[workspace]\nmembers = [\"a\", \"e/*\"]\n[workspace.package]\nlicense = \"PolyForm-Noncommercial-1.0.0\"\n";
        let inherits = "[package]\nlicense.workspace = true\n";
        let readme = "[PolyForm Noncommercial License 1.0.0](LICENSE)";
        let with = |text: &str, more: &[(&str, &str)]| found("license", &[&[("LICENSE", text), ("Cargo.toml", root), ("a/Cargo.toml", inherits), ("README.md", readme)], more].concat());
        assert_eq!(with(real, &[("e/f/Cargo.toml", inherits)]), [""; 0]);
        assert_eq!(with(&real.replacen("software", "Software", 1), &[]), ["LICENSE:3"]);
        assert_eq!(with(real, &[("LICENSE-MIT", ""), ("README.md", "")]), ["LICENSE-MIT:1", "README.md:1"]);
        assert_eq!(with(real, &[("b/Cargo.toml", inherits), ("c/Cargo.toml", "[package]\nlicense = \"MIT\"\n"), ("d/Cargo.toml", "[package]\n")]), ["b/Cargo.toml:2", "c/Cargo.toml:2", "d/Cargo.toml:1"]);
    }
}
