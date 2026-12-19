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
/// 記録・再生されるホストの契約。
const TRAITS: [&str; 4] = ["pub trait Storage", "pub trait Clock", "pub trait Console", "pub trait Control"];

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
    let trace = repo.text(TRACE_RS);
    for (path, text, needle, why) in [
        (TRACE_RS, trace, "pub const BUILD: &str = env!(\"SAKE_BUILD\");", "記録が名乗るビルドの識別 (BUILD) を build.rs の SAKE_BUILD から取っていない"),
        (TRACE_RS, trace, "\"sake {} build {BUILD} crt {} kome {KOME_REVISION}\", env!(\"CARGO_PKG_VERSION\"), embedded(&sake_crt::RUNTIMES))", "ランタイムの revision がビルドの識別と、組み込んだ C のランタイムの DLL のバイト列の識別を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&dir.join(\"src\"), &mut files)?;", "ビルドの識別が crate のソースを含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&dir.join(\"build\"), &mut files)?;", "ビルドの識別が crate の build script の部品 (build/) を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "files.push(dir.join(\"build.rs\"));", "ビルドの識別が crate の build script を含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "walk(&guest.join(\"crt\"), &mut files)?;", "ビルドの識別が C のランタイムのソースを含まない"),
        (BUILD_RS, repo.text(BUILD_RS), "println!(\"cargo:rerun-if-changed={}\", crates.display());", "ソースが変わってもビルドの識別を計り直さない"),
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

/// 台本のホスト。
pub(crate) const SCRIPTED_RS: &str = "crates/sake/src/trace/scripted.rs";
/// 出している転送。
const FLIGHT_RS: &str = "crates/sake/src/run/flight.rs";

/// 記録を縮めるときは、呼び出し側が選んだ失敗の条件 (`Keep`) を元の記録で確かめてから保たせ、
/// 短い転送をまとめるときは続きが運んだバイト数の後の続きであることを確かめ、書き込みの
/// 終端に内容を求めない。続きの形 (`Transfer::after`) はランタイムと台本で一つ。
pub fn minimize_keeps(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in [
        (TRACE_RS, "pub fn minimize<'p, X: Executor>(trace: &Trace, executor: &mut X, program: impl Into<Program<'p>>, options: Options, keep: &Keep)", "縮小が失敗の条件を受け取らない"),
        (TRACE_RS, "    if !keep.holds(trace, &outcome, trace) {\n        return Err(ReplayError::NotKept);", "元の記録が失敗の条件を満たすか確かめていない"),
        (TRACE_RS, "keep.holds(trace, &outcome, &candidate)", "縮めた記録が失敗の条件を保つか確かめていない"),
        (SCRIPTED_RS, "            if part.transfer != transfer.after(done)? {\n                return None;", "まとめる続きが、運んだバイト数の後の続きか確かめていない"),
        (SCRIPTED_RS, "IoOutcome::Done { transferred } if reads =>", "書き込みの終端にも読んだ内容を求めている (短い書き込みをまとめられない)"),
        (FLIGHT_RS, "        self.transfer.after(self.done)", "ランタイムの続きの形が Transfer::after と別にある"),
    ] {
        if !repo.text(path).replace("\r\n", "\n").contains(needle) {
            report.add(path, 1, format!("{why} (縮めた記録が別の失敗を写す)"));
        }
    }
}

/// 壊し方: ランタイムの識別が、組み込んだ C のランタイムの DLL のバイト列を名乗らない。
pub(crate) fn no_crt_bytes(repo: &mut Repo) {
    repo.edit(TRACE_RS, |text| text.replace(&[", embedded(&sake_crt::RUNT", "IMES))"].concat(), ", BUILD)"));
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

/// 壊し方: kome-contract だけを、kome とは別の確かにある revision に固定する。
pub(crate) fn mismatched_contract_revision(repo: &mut Repo) {
    let kome = "8aa77ae1144cef5ab691a4e8119f351137b1e283";
    let other = "f0e5c3befae2097066db72150c975c25b156f9d6";
    repo.edit(ROOT_MANIFEST, |text| {
        text.replacen(&format!("kome-contract = {{ git = \"https://github.com/komodaru/kome\", rev = \"{kome}\" }}"), &format!("kome-contract = {{ git = \"https://github.com/komodaru/kome\", rev = \"{other}\" }}"), 1)
    });
    repo.edit("Cargo.lock", |text| {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        if let Some(at) = lines.iter().position(|line| line == "name = \"kome-contract\"")
            && let Some(source) = lines.get_mut(at.saturating_add(2))
        {
            *source = source.replace(kome, other);
        }
        let mut out = lines.join("\n");
        out.push('\n');
        out
    });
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

/// kome の保持を確かめない読み取り (Kernel::observe) を使わない。
pub(crate) const KOME_OBSERVE_RULE: crate::Rule = crate::Rule {
    id: "kome-observe",
    about: "kome の保持を確かめない読み取り (Kernel::observe) を使わない",
    check: kome_observe,
    breaks: &[observing],
};

/// kome の `Kernel::observe` は、保持を確かめずに資源の数や中身を読む、kome 自身の試験とモデル比較のための口。
/// sake は、保持を確かめる読み取り (`signal_count(process, ..)` など) だけを使う (自前レビュー kome 282563c §S2)。
pub fn kome_observe(repo: &Repo, report: &mut Report) {
    // この検査の文字列そのものに当たらないよう、分けて書く。
    let needle = [".obs", "erve()"].concat();
    for (path, text) in repo.under("crates/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            if line.contains(&needle) && !line.trim_start().starts_with("//") {
                report.add(path, at.saturating_add(1), "kome の observe() (保持を確かめない読み取り) を使っている。保持するプロセスを渡す読み取りを使う");
            }
        }
    }
}

/// 自己試験: 保持を確かめない読み取りを使う。
pub fn observing(repo: &mut Repo) {
    repo.append("crates/sake/src/run.rs", &["fn peek(kernel: &kome::Kernel, object: kome::ObjectId) -> u64 { kernel.obs", "erve().signal_count(object).unwrap_or(0) }"].concat());
}
