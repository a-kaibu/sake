//! kome の固定と、記録と再生の完全さ: kome は一か所で revision を固定し、記録が名乗る
//! ランタイムの revision はそれと同じでビルドの識別 (ソースのハッシュ) を含み、ホストの契約の全ての要求が記録を通ること。

use crate::{Repo, Report};

const ROOT_MANIFEST: &str = "Cargo.toml";
/// 記録と再生の入口。
pub(crate) const TRACE_RS: &str = "crates/sake/src/trace/mod.rs";
/// ビルドの識別を計る build script。
pub(crate) const BUILD_RS: &str = "crates/sake/build.rs";
/// ホストの契約。
pub(crate) const HOST_RS: &str = "crates/sake/src/host/mod.rs";
/// 組み込んだ DLL。
const CRT_RS: &str = "crates/sake-crt/src/lib.rs";
/// 記録・再生されるホストの契約。
const TRAITS: [&str; 5] = ["pub trait Namespace", "pub trait Transfers", "pub trait Clock", "pub trait Console", "pub trait Control"];

/// kome の取り元。
const KOME_SOURCE: &str = "source = \"git+https://github.com/komodaru/kome?rev=";
/// 別のワークスペース (fuzz/ など) の Cargo.lock。
pub(crate) const FUZZ_LOCK: &str = "fuzz/Cargo.lock";

/// どの Cargo.lock の kome も根の Cargo.toml が固定した revision を指す (一か所だけ上げると、
/// `--locked` の CI が別のワークスペースで初めて落ちる)。
fn locks_agree(repo: &Repo, rev: &str, report: &mut Report) {
    let pinned = format!("{KOME_SOURCE}{rev}#");
    for (path, text) in repo.under("", "Cargo.lock") {
        for (number, line) in (1..).zip(text.lines()) {
            if line.starts_with(KOME_SOURCE) && (rev.is_empty() || !line.starts_with(&pinned)) {
                report.add(path, number, format!("Cargo.lock の kome を根の Cargo.toml の revision {rev} に合わせる (cargo update -p kome)"));
            }
        }
    }
}

/// 記録の revision がワークスペースの kome と同じで、ホストの契約に既定の実装が無い
/// (記録・再生のホストが全ての要求を自分で実装し、記録を通らない要求が無い)。
pub fn replay_complete(repo: &Repo, report: &mut Report) {
    let rev = repo
        .text(ROOT_MANIFEST)
        .lines()
        .find(|line| line.starts_with("kome = "))
        .and_then(|line| line.split("rev = \"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("");
    let constant = repo.text(TRACE_RS).lines().enumerate().find(|(_, line)| line.starts_with("pub const KOME_REVISION: &str = "));
    match constant {
        None => report.add(TRACE_RS, 1, "記録が名乗る kome の revision (KOME_REVISION) が無い"),
        Some((at, line)) if !line.contains(&format!("\"{rev}\"")) || rev.is_empty() => {
            report.add(TRACE_RS, at.saturating_add(1), format!("KOME_REVISION をワークスペースの kome の revision {rev} に合わせる"));
        }
        Some(_) => {}
    }
    locks_agree(repo, rev, report);
    embedded_whole(repo, report);
    let trace = repo.text(TRACE_RS);
    for (path, text, needle, why) in [
        (TRACE_RS, trace, "pub const BUILD: &str = env!(\"SAKE_BUILD\");", "記録が名乗るビルドの識別 (BUILD) を build.rs の SAKE_BUILD から取っていない"),
        (TRACE_RS, trace, "\"sake {} build {BUILD} crt {} kome {KOME_REVISION}\", env!(\"CARGO_PKG_VERSION\"), embedded(&sake_crt::EMBEDDED))", "ランタイムの revision がビルドの識別と、組み込んだ C のランタイムの DLL のバイト列の識別を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&dir.join(\"src\"), &mut files)?;", "ビルドの識別が crate のソースを含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&dir.join(\"build\"), &mut files)?;", "ビルドの識別が crate の build script の部品 (build/) を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "files.push(dir.join(\"build.rs\"));", "ビルドの識別が crate の build script を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&guest.join(\"crt\"), &mut files)?;", "ビルドの識別が C のランタイムのソースを含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "for dir in [&crates, &guest.join(\"crt\")] {", "ソースが変わってもビルドの識別を計り直さない"),
    ] {
        if !text.contains(needle) {
            report.add(path, 1, format!("{why} (別のビルドで録った記録を再生してしまう)"));
        }
    }
    let host = repo.text(HOST_RS);
    for name in TRAITS {
        let Some(start) = host.lines().position(|line| line.starts_with(name)) else {
            report.add(HOST_RS, 1, format!("ホストの契約 `{name}` が無い"));
            continue;
        };
        for (at, line) in host.lines().enumerate().skip(start.saturating_add(1)) {
            if line.starts_with('}') {
                break;
            }
            let code = line.trim();
            if code.starts_with("fn ") && !code.ends_with(';') {
                report.add(HOST_RS, at.saturating_add(1), "ホストの契約に既定の実装を書かない (記録と再生のホストを通らない要求になる)");
            }
        }
    }
}

/// kome はワークスペースの一か所で、komodaru/kome の 40 桁の revision で固定する。
pub fn kome_pinned(repo: &Repo, report: &mut Report) {
    let pinned = repo.text(ROOT_MANIFEST).lines().enumerate().find(|(_, line)| line.starts_with("kome = "));
    match pinned {
        None => report.add(ROOT_MANIFEST, 1, "ワークスペースに kome の指定が無い"),
        Some((at, line)) => {
            let rev = line.split("rev = \"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("");
            let full = rev.len() == 40 && rev.bytes().all(|byte| byte.is_ascii_hexdigit());
            if !full || line.contains("branch") || line.contains("tag") || !line.contains("git = \"https://github.com/komodaru/kome\"") {
                report.add(ROOT_MANIFEST, at.saturating_add(1), "kome は komodaru/kome の 40 桁の revision で固定する");
            }
        }
    }
    // 契約の解析 (kome-contract) は kome と同じ revision。
    let rev_of = |prefix: &str| repo.text(ROOT_MANIFEST).lines().enumerate().find(|(_, line)| line.starts_with(prefix)).map(|(at, line)| (at, line.split("rev = \"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("").to_owned()));
    if let Some((at, contract)) = rev_of("kome-contract = ")
        && rev_of("kome = ").is_none_or(|(_, kome)| kome != contract)
    {
        report.add(ROOT_MANIFEST, at.saturating_add(1), "kome-contract は kome と同じ revision で固定する");
    }
    for (path, text) in repo.under("crates/", "Cargo.toml") {
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("kome") && !line.contains("kome.workspace = true") && !line.contains("kome-contract.workspace = true") {
                report.add(path, at.saturating_add(1), "kome はワークスペースの指定 (`kome.workspace = true`) だけを使う");
            }
        }
    }
}

/// sake-crt に組み込んだ DLL のどれもが、記録の見分けに使う一覧 (EMBEDDED) に入っている。
fn embedded_whole(repo: &Repo, report: &mut Report) {
    let text = repo.text(CRT_RS);
    let listed = text.lines().find_map(|line| line.strip_prefix("pub const EMBEDDED: ")).unwrap_or_default();
    for (at, line) in text.lines().enumerate() {
        let Some((name, value)) = line.strip_prefix("pub const ").and_then(|rest| rest.split_once(": &[u8] = ")) else { continue };
        if value.starts_with("include_bytes!") && !listed.contains(&format!(", {name})")) {
            report.add(CRT_RS, at.saturating_add(1), format!("組み込んだ {name} が EMBEDDED に無い (この DLL だけが違うランタイムの記録を、再生が見分けない)"));
        }
    }
}

/// 壊し方: x64 の DLL を、記録の見分けに使う一覧に入れ忘れる。
pub(crate) fn unlisted_dll(repo: &mut Repo) {
    repo.edit(CRT_RS, |text| text.replace("; 3] = [", "; 2] = [").replace(", (\"x64/kernelbase.dll\", KERNELBASE64)", ""));
}

/// 壊し方: ランタイムの識別が、組み込んだ C のランタイムの DLL のバイト列を名乗らない。
pub(crate) fn no_crt_bytes(repo: &mut Repo) {
    repo.edit(TRACE_RS, |text| text.replace(&[", embedded(&sake_crt::EMBE", "DDED))"].concat(), ", BUILD)"));
}

/// 壊し方: ビルドの識別が crate の build/ を含まない。
pub(crate) fn no_build_dir(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replace(&["walk(&dir.join(\"bu", "ild\"), &mut files)?;"].concat(), ""));
}

/// 壊し方: ビルドの識別が crate の build.rs を含まない。
pub(crate) fn no_build_rs(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replace(&["files.push(dir.join(\"bu", "ild.rs\"));"].concat(), ""));
}

/// 壊し方: ビルドの識別が C のランタイムのソースを含まない。
pub(crate) fn no_crt_sources(repo: &mut Repo) {
    repo.edit(BUILD_RS, |text| text.replace(&["walk(&guest.join(\"cr", "t\"), &mut files)?;"].concat(), ""));
}

/// 自己試験の道具: ルートのマニフェストの kome の `rev = ".."` を `with` に置き換える。
pub(crate) fn replace_rev(text: &str, with: &str) -> String {
    text.lines()
        .map(|line| {
            if line.starts_with("kome = ") {
                match (line.find("rev = \""), line.rfind('"')) {
                    (Some(start), Some(end)) => format!("{}{with}{}\n", line.get(..start).unwrap_or(""), line.get(end.saturating_add(1)..).unwrap_or("")),
                    (Some(_) | None, _) => format!("{line}\n"),
                }
            } else {
                format!("{line}\n")
            }
        })
        .collect()
}

/// 自己試験: fuzz/ の Cargo.lock だけ古い kome を指す。
pub(crate) fn stale_lock(repo: &mut Repo) {
    repo.edit(FUZZ_LOCK, |text| text.replacen(KOME_SOURCE, &format!("{KOME_SOURCE}0"), 1));
}

/// kome-pinned の壊し方。
pub(crate) const PINNED_BREAKS: [fn(&mut Repo); 4] = [
    |repo| repo.edit(crate::rules::ROOT_MANIFEST, |text| replace_rev(text, "branch = \"main\"")),
    |repo| repo.edit(crate::rules::ROOT_MANIFEST, |text| replace_rev(text, "rev = \"d74ea60\"")),
    |repo| repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("kome.workspace = true", "kome = { path = \"../../../kome/crates/kome\" }")),
    |repo| repo.edit(crate::rules::ROOT_MANIFEST, |text| text.replacen("kome-contract = { git = \"https://github.com/komodaru/kome\", rev = \"", "kome-contract = { git = \"https://github.com/komodaru/kome\", rev = \"0", 1)),
];
