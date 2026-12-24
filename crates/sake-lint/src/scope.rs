//! 検査の範囲: ワークスペースの外の unsafe と、篩型の検査を外す属性。

use std::collections::BTreeSet;

use crate::rules::{CI, CPU_MANIFEST, SAKE_MANIFEST, VM_RS};
use crate::{Repo, Report, Rule, arch, exceptions};

/// 製品の crate の置き場。試験・検査・計測・lint の crate は外す。
pub(crate) const PRODUCT: &[&str] = &[
    "crates/sake/src/",
    "crates/sake-arm64/src/",
    "crates/sake-cli/src/",
    "crates/sake-core/src/",
    "crates/sake-cpu/src/",
    "crates/sake-crt/src/",
    "crates/sake-files/src/",
    "crates/sake-process/src/",
    "crates/sake-guestmem/src/",
    "crates/sake-mem/src/",
    "crates/sake-raster/src/",
    "crates/sake-pe/src/",
    "crates/sake-shader/src/",
    "crates/sake-font/src/",
    "crates/sake-vector/src/",
    "crates/sake-variant/src/",
    "crates/sake-shape/src/",
    "crates/sake-host-fake/src/",
    "crates/sake-host-native/src/",
    "crates/sake-isa/src/",
    "crates/sake-jit/src/",
    "crates/sake-image/src/",
    "crates/sake-gl/src/",
    "crates/sake-linux/src/",
    "crates/sake-mac/src/",
    "crates/sake-macho/src/",
    "crates/sake-mpeg1/src/",
    "crates/sake-node/src/",
    "crates/sake-ssa/src/",
    "crates/sake-wasm/src/",
    "crates/sake-wasmi/src/",
    "crates/sake-win16/src/",
    "crates/sake-win64/src/",
    "crates/sake-x64/src/",
];

/// 製品の範囲の外で Flux が確かめる crate。
const FLUX_ONLY: [&str; 1] = ["crates/sake-meter/src/"];

/// [`PRODUCT`] の中の、試験と証明でないファイル。
pub(crate) fn product(repo: &Repo) -> Vec<(&str, &str)> {
    PRODUCT
        .iter()
        .flat_map(|prefix| repo.under(prefix, ".rs"))
        .filter(|(path, _)| !path.ends_with("/tests.rs") && !path.ends_with("/proofs.rs") && !path.contains("/proofs/"))
        .collect()
}

/// Flux で検査する crate は全て [`PRODUCT`] にある (新しい crate を足し忘れると、篩型や互換設定の規則がどれも見ない)。
fn listed(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let sources = path.replacen("Cargo.toml", "src/", 1);
        let known = PRODUCT.contains(&sources.as_str()) || FLUX_ONLY.contains(&sources.as_str());
        if text.contains("[package.metadata.flux]") && !known {
            report.add(path, 1, "Flux で検査する crate が製品の crate の一覧 (sake-lint の scope.rs の PRODUCT) に無い");
        }
    }
}

/// ワークスペースの外 (checks/) の unsafe は、docs/exceptions.toml の例外がある所だけ。
pub fn unsafe_outside(repo: &Repo, report: &mut Report) {
    let ledger = exceptions::exceptions(repo, report);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (path, text) in repo.under("checks/", ".rs") {
        let Some(dir) = path.splitn(3, '/').take(2).reduce(|_, name| name).map(|name| format!("checks/{name}")) else { continue };
        let uses = !arch::unsafe_lines(path, text, report).is_empty();
        if !uses {
            continue;
        }
        seen.insert(dir.clone());
        if exceptions::find(&ledger, "ARCH005-unsafe", &dir).is_none() {
            report.add(path, 1, format!("unsafe: {dir} は docs/exceptions.toml に ARCH005-unsafe の例外が無い"));
        }
    }
    for exception in ledger.iter().filter(|exception| exception.rule == "ARCH005-unsafe") {
        if exception.location.starts_with("checks/") && !seen.contains(&exception.location) {
            report.add(exceptions::EXCEPTIONS, exception.line, format!("{} はもう unsafe を使わない (例外を消す)", exception.location));
        }
    }
}

/// 篩型の検査。
pub(crate) const FLUX_SH: &str = "scripts/ci/flux.sh";
/// 検査器の効き目を確かめるために壊す所。
const ALU_RS: &str = "crates/sake-cpu/src/alu.rs";
/// Flux が確かめられない、trait object を持つ型。
const UNSIZED_OWNERS: [&str; 3] = ["Box<dyn", "Rc<dyn", "Arc<dyn"];
/// Flux の標準ライブラリの篩型を読む宣言。
const FLUX_CORE: &str = "#[cfg(flux)]\nextern crate flux_core;\n";
/// その壊し方: 実際に桁あふれする変更。
const FLUX_BREAK: &str = "s/^    if count == 0 {$/    if count == 32 {/";

/// 篩型の検査の範囲。
pub fn flux_scope(repo: &Repo, report: &mut Report) {
    listed(repo, report);
    if !repo.text(CI).contains("run: scripts/ci/flux.sh") {
        report.add(CI, 1, "CI に scripts/ci/flux.sh を走らせるジョブが無い");
    }
    // 製品の crate (契約を求める範囲と同じ) は全て Flux で確かめる。
    for prefix in PRODUCT {
        let manifest = prefix.replace("src/", "Cargo.toml");
        let manifest_text = repo.text(&manifest).replace("\r\n", "\n");
        if !manifest_text.contains("[package.metadata.flux]\nenabled = true") {
            report.add(&manifest, 1, "製品の crate で Flux の検査を有効にする ([package.metadata.flux] enabled = true)");
        }
    }
    // Flux で確かめる crate は全て Flux の標準ライブラリの篩型 (flux_core) を読む。読む crate と読まない crate が
    // 混じると、Option などの篩型の形が crate ごとに食い違い、他の crate の関数を呼ぶ所で Flux が内部の誤りで止まる。
    for (manifest, manifest_text) in repo.under("crates/", "/Cargo.toml") {
        if !manifest_text.contains("[package.metadata.flux]\nenabled = true") {
            continue;
        }
        let lib = manifest.replace("Cargo.toml", "src/lib.rs");
        let root = if repo.has(&lib) { lib } else { manifest.replace("Cargo.toml", "src/main.rs") };
        if !repo.text(&root).contains(FLUX_CORE) {
            report.add(&root, 1, "Flux で確かめる crate の根が flux_core を読まない (`#[cfg(flux)]\\nextern crate flux_core;` を書く)");
        }
    }
    // 固定した版の Flux は `Box<T>` から `Box<dyn ..>` への変換を扱えず、その関数の検査が内部の誤りで
    // 止まる。trait object を持つなら借り (`&mut dyn ..`) にし、持ち主は具体的な型 (関連型) で持つ。
    for (path, text) in product(repo) {
        for (line, code) in arch::code_lines(text) {
            if let Some(owner) = UNSIZED_OWNERS.iter().find(|owner| code.contains(*owner)) {
                report.add(path, line, format!("`{owner} ..>` は Flux が確かめられない: 借り (`&mut dyn ..`) か具体的な型にする"));
            }
        }
    }
    // 可変の借りを含む組への型紙 (`if let (A, Some(b)) = (x, &mut self.f)`) は、その関数の検査が内部の誤りで止まる。
    for (path, text) in product(repo) {
        for (line, code) in arch::code_lines(text) {
            let pattern = code.contains("if let (") || code.contains("match (");
            if pattern && code.contains(", &mut ") {
                report.add(path, line, "可変の借りを含む組の型紙は Flux が止まる: 条件を分けて `matches!(..) && let Some(..) = x.as_mut()` にする");
            }
        }
    }
    // 他の crate の `Bus` のメモリの読み (`bus.fetch(..)`・`bus.load(..)`) の結果を `.ok()`・`.is_err()`・`.is_ok()` で
    // 読むと、その関数の検査が内部の誤りで止まる (sake-cpu の中の同じ書き方は通る)。計測器の借り
    // (`meter()` の `Option<&mut dyn Meter>`) を閉包 (`and_then`・`map`) で読むのも同じ。
    for (path, text) in product(repo).into_iter().filter(|(path, _)| !path.starts_with("crates/sake-cpu/")) {
        for (line, code) in arch::code_lines(text) {
            let read = [".fetch(", ".load("].iter().any(|call| code.contains(call)) && [").ok()", ").is_err()", ").is_ok()"].iter().any(|then| code.contains(then));
            let lent = [".meter().and_then(", ".meter().map("].iter().any(|then| code.contains(then));
            // 内容を置く領域の借り (`region: &mut dyn Region`) のメソッドを閉包の中で呼ぶのも同じ (2026-12-02、
            // `at.checked_add(len).map(|end| region.reserve(end))`)。
            // (`is_some_and(|at| region.read(..))` の真偽で読む形は通る。値を `map` で包む形が止まる)。
            let region = code.split(".map(|").nth(1).and_then(|rest| rest.split('|').nth(1)).is_some_and(|body| body.trim_start().starts_with("region."));
            if read || lent || region {
                report.add(path, line, "他の crate の Bus の読みや計測器・領域の借りの結果を `.ok()`・`.is_err()`・閉包で読むと Flux が止まる: `match` か `let .. else` で `Ok`・`Err` (`Some`・`None`) を見る");
            }
        }
    }
    for (path, text) in product(repo) {
        for line in tuple_clones(text) {
            report.add(path, line, "組の欄を持つ構造体の導いた `Clone` (Copy でない) は Flux が止まる: 写せる欄は写して作る `Clone` を書く");
        }
    }
    // 検査器の効き目は、同じ意味の書き換え (`% 32` と `& 31`) ではなく、実際に桁あふれする変更
    // (shift の回数 0 の早期の return を起こらない条件にする) で確かめる。
    let flux = repo.text(FLUX_SH);
    if !flux.contains(FLUX_BREAK) || flux.contains("& 31") {
        report.add(FLUX_SH, 1, format!("検査器の効き目を、実際に桁あふれする変更 (`{FLUX_BREAK}`) で確かめていない"));
    }
    // 全ての crate を一度の cargo flux で検査する (crate ごとに呼ぶと features の組が変わり、共通の依存を何度も検査し直す)。
    if !flux.contains("cargo flux \"${packages[@]}\"") || flux.contains("cargo flux -p \"$") {
        report.add(FLUX_SH, 1, "cargo flux を crate ごとに呼んでいる (全ての crate を一度に `cargo flux \"${packages[@]}\"` で検査する)");
    }
    let alu = repo.text(ALU_RS).replace("\r\n", "\n");
    if !alu.contains("    let count = count % 32;\n    if count == 0 {\n        return (a, Update::NONE);") {
        report.add(ALU_RS, 1, "flux.sh が壊す shift の回数 0 の扱いが無い (壊す変更を合わせる)");
    }
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in repo.under("crates/", ".rs") {
        for (line, code) in arch::code_lines(text) {
            let skips = ["flux_rs::trusted", "flux_rs::ignore", "flux::trusted", "flux::ignore"].iter().any(|attr| code.contains(attr));
            if skips && exceptions::find(&ledger, "flux-scope", path).is_none() {
                report.add(path, line, "Flux の検査を外す属性: docs/exceptions.toml に flux-scope の例外が無い");
            }
        }
    }
}

/// `Copy` を伴わずに `Clone` を導いた、名前のある欄の構造体のうち、組の型 (`(i32, i32)`) の欄を持つものの、
/// その欄の行 (1 から)。固定した版の Flux は導いた `clone` の中の組の `clone` で内部の誤りを出す。
fn tuple_clones(text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut cloned = false;
    let mut inside = false;
    for (at, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[derive(") {
            cloned = trimmed.contains("Clone") && !trimmed.contains("Copy");
        } else if cloned && trimmed.contains("struct ") && trimmed.ends_with('{') {
            inside = true;
        } else if inside && trimmed == "}" {
            (inside, cloned) = (false, false);
        } else if inside && !trimmed.starts_with("//") && trimmed.split_once(": ").is_some_and(|(_, ty)| ty.starts_with('(')) {
            found.push(at.saturating_add(1));
        } else if !trimmed.starts_with("#[") && !trimmed.starts_with("///") && !inside {
            cloned = false;
        }
    }
    found
}

const NEXTEST: &str = ".config/nextest.toml";
const TEST_SH: &str = "scripts/ci/test.sh";
/// CI の試験の二つの受け持ちと、その crate。
const TEST_PARTS: [(&str, &str); 2] = [("lint", "-p sake-lint"), ("product", "--workspace --exclude sake-lint")];
pub(crate) const TESTS_TXT: &str = "docs/tests.txt";
/// 本物の Arm の Linux だけにある試験の一覧と、その名前の始まり、照合する台本とその行。
const TESTS_ARM64: &str = "docs/tests-arm64.txt";
const ARM64_ONLY: [&str; 2] = ["sake-linux::arm64 arm64::native::", "sake-linux::files record::native::"];
const ARM64_SH: &str = "scripts/ci/arm64-linux.sh";
const ARM64_LISTED: &str = "| LC_ALL=C sort | diff docs/tests-arm64.txt -\n";

/// 試験の一覧 (docs/tests.txt): 空でなく、名前の順に一つずつ並び、どの試験の関数も
/// リポジトリにある (試験を消したら、走らせる前にここで見つかる)。
fn listed_tests(repo: &Repo, report: &mut Report) {
    // 試験ごとに全てのソースを探すと遅い (試験の数 × ソースの大きさ)。関数の名前を一度だけ集める。
    let mut functions: BTreeSet<&str> = BTreeSet::new();
    for (_, text) in repo.under("crates/", ".rs").chain(repo.under("checks/", ".rs")) {
        for piece in text.split("fn ").skip(1) {
            if let Some((name, _)) = piece.split_once('(') {
                functions.insert(name);
            }
        }
    }
    for list in [TESTS_TXT, TESTS_ARM64] {
        existing_tests(repo, report, list, &functions);
    }
    let lines: Vec<&str> = [TESTS_TXT, TESTS_ARM64].into_iter().flat_map(|list| repo.text(list).lines()).collect();
    scenario_tests_listed(repo, report, &lines);
    unit_tests_listed(repo, report, &lines);
    every_test_listed(repo, report, &lines);
    // 他の機械の試験は、その機械で走った集まりと照合する。普通の試験の一覧に混ぜると、試験のジョブで必ず欠ける。
    if !repo.text(ARM64_SH).contains(ARM64_LISTED) {
        report.add(ARM64_SH, 1, format!("Arm の機械だけの試験を {TESTS_ARM64} と照合していない (`{ARM64_LISTED}`)"));
    }
    for (list, here) in [(TESTS_TXT, false), (TESTS_ARM64, true)] {
        for (at, line) in repo.text(list).lines().enumerate() {
            if ARM64_ONLY.iter().any(|only| line.starts_with(only)) != here {
                report.add(list, at.saturating_add(1), format!("Arm の機械だけの試験 ({ARM64_ONLY:?}) は {TESTS_ARM64} に、他の試験は {TESTS_TXT} に置く"));
            }
        }
    }
}

/// 一覧 `list` は空でなく、名前の順に一つずつ並び、どの試験の関数もその binary にある。`functions` はリポジトリの関数の名前。
fn existing_tests(repo: &Repo, report: &mut Report, list: &str, functions: &BTreeSet<&str>) {
    let lines: Vec<&str> = repo.text(list).lines().collect();
    if lines.is_empty() {
        report.add(list, 1, "試験の一覧が空");
    }
    for (at, pair) in lines.windows(2).enumerate() {
        if let [before, after] = pair
            && before >= after
        {
            report.add(list, at.saturating_add(2), "試験の一覧が名前の順に一つずつ並んでいない");
        }
    }
    for (at, line) in lines.iter().enumerate() {
        let Some((_, name)) = line.split_once(' ') else {
            report.add(list, at.saturating_add(1), "binary と試験の名前の二つの語でない");
            continue;
        };
        let function = name.rsplit("::").next().unwrap_or(name);
        if !functions.contains(function) {
            report.add(list, at.saturating_add(1), format!("一覧の試験 {function} の関数が無い"));
        } else if let Some(binary) = line.split_once(' ').map(|(binary, _)| binary)
            && !in_test_binary(repo, binary, function)
        {
            report.add(list, at.saturating_add(1), format!("一覧の試験 {function} の関数が試験の binary {binary} に無い (試験を別の binary へ移した)"));
        }
    }
}

/// どの crate の `#[test]` の関数も、その crate の binary の試験として docs/tests.txt にある (モジュールまでは見ない。
/// 足し忘れは、全ての試験を走らせ終えた CI の照合でしか見つからなかった)。
fn every_test_listed(repo: &Repo, report: &mut Report, listed: &[&str]) {
    let known: BTreeSet<(&str, &str)> = listed
        .iter()
        .filter_map(|line| line.split_once(' '))
        .map(|(binary, name)| (binary.split("::").next().unwrap_or(binary), name.rsplit("::").next().unwrap_or(name)))
        .collect();
    for (path, text) in repo.under("crates/", ".rs") {
        let Some(krate) = path.split('/').nth(1) else { continue };
        let lines: Vec<&str> = text.lines().collect();
        // 文字列の中のソースは試験でない。名前を引数で受け取るマクロの試験は、走った試験の集まりとの照合が見る。
        for (at, _) in arch::code_lines(text).filter(|(_, code)| code.trim() == "#[test]") {
            let Some(name) = lines.iter().skip(at).find_map(|line| line.trim().strip_prefix("fn ")).and_then(|rest| rest.split('(').next()) else { continue };
            if !name.starts_with('$') && !known.contains(&(krate, name)) {
                report.add(path, at, format!("試験 {krate} の {name} が {TESTS_TXT} に無い"));
            }
        }
    }
}

/// crate の src の下のファイル `relative` (src からの相対) の、そのファイルの試験のモジュール (`<名前>/tests.rs` か、ファイルの中の `mod tests {`) の
/// モジュールのパス (`win::pixels::tests`)。試験のモジュールでなければ `None`。
fn unit_test_module(relative: &str, text: &str) -> Option<String> {
    let relative = relative.strip_suffix(".rs")?;
    if relative == "tests" {
        return Some(String::from("tests"));
    }
    if let Some(parent) = relative.strip_suffix("/tests") {
        return Some(format!("{}::tests", parent.replace('/', "::")));
    }
    if !text.lines().any(|line| line == "mod tests {") {
        return None;
    }
    let module = relative.strip_suffix("/mod").unwrap_or(relative);
    if module == "lib" {
        return Some(String::from("tests"));
    }
    Some(format!("{}::tests", module.replace('/', "::")))
}

/// src/lib.rs の無い crate の単体試験の名前が、crate の名前の後に付ける実行ファイルの名前 (`::bin/sake`。Cargo.toml の `[[bin]]`)。
fn binary_name(repo: &Repo, krate: &str) -> String {
    let text = repo.text(&format!("crates/{krate}/Cargo.toml"));
    let named = text.split_once("[[bin]]").and_then(|(_, rest)| rest.lines().find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"')));
    format!("::bin/{}", named.unwrap_or(krate))
}

/// どの crate の単体試験も (`<名前>/tests.rs` と、ファイルの中の `mod tests {` の後の `#[test]` の関数)
/// docs/tests.txt にある (crate を足したときも。足し忘れを CI の試験の照合より先に見つける)。
fn unit_tests_listed(repo: &Repo, report: &mut Report, listed: &[&str]) {
    for (path, text) in repo.under("crates/", ".rs") {
        let Some((krate, relative)) = path.strip_prefix("crates/").and_then(|rest| rest.split_once("/src/")) else { continue };
        let Some(module) = unit_test_module(relative, text) else { continue };
        // ファイルの中の試験のモジュールは `mod tests {` の行より後だけを見る。
        let start = if path.ends_with("/tests.rs") { 0 } else { text.lines().position(|line| line == "mod tests {").unwrap_or(0) };
        let binary = if repo.has(&format!("crates/{krate}/src/lib.rs")) { String::new() } else { binary_name(repo, krate) };
        unlisted_tests(report, listed, path, text, start, &format!("{krate}{binary} {module}::"));
    }
}

/// 結合試験の binary (`<crate>::<名前>`、crates/<crate>/tests/<名前>.rs) に関数があるか。`#[path = "..."]` で
/// 取り込むファイルも見る。crate の中の単体試験 (binary が crate の名前だけ) は、関数の名前だけで見る。
fn in_test_binary(repo: &Repo, binary: &str, function: &str) -> bool {
    let Some((krate, file)) = binary.split_once("::") else {
        return true;
    };
    let dir = format!("crates/{krate}/tests/");
    let main = repo.text(&format!("{dir}{file}.rs"));
    if main.is_empty() {
        return true;
    }
    let wanted = format!("fn {function}(");
    let included = main.lines().filter_map(|line| line.trim().strip_prefix("#[path = \"").and_then(|rest| rest.strip_suffix("\"]")));
    main.contains(&wanted) || included.into_iter().any(|path| repo.text(&format!("{dir}{path}")).contains(&wanted))
}

/// 縦断シナリオの試験 (crates/sake/tests/<名前>.rs の先頭のモジュール、モジュールの無いファイルではファイルの根) の `#[test]` の
/// 関数は、どれも docs/tests.txt にある (足し忘れを CI の試験の照合より先に見つける)。
fn scenario_tests_listed(repo: &Repo, report: &mut Report, listed: &[&str]) {
    for (path, text) in repo.under("crates/sake/tests/", ".rs") {
        let Some(file) = path.strip_prefix("crates/sake/tests/").and_then(|rest| rest.strip_suffix(".rs")) else { continue };
        if file.contains('/') {
            continue;
        }
        let module = text.lines().find_map(|line| line.strip_prefix("mod ").and_then(|rest| rest.strip_suffix(" {")));
        let prefix = module.map_or_else(|| format!("sake::{file} "), |module| format!("sake::{file} {module}::"));
        unlisted_tests(report, listed, path, text, 0, &prefix);
    }
}

/// `text` の `start` 行目より後の `#[test]` の関数のうち、`<prefix><名前>` (prefix は binary の後の空白か `::` で終わる) が docs/tests.txt に無いものを報告する。
fn unlisted_tests(report: &mut Report, listed: &[&str], path: &str, text: &str, start: usize, prefix: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (at, line) in lines.iter().enumerate().skip(start) {
        // ファイルの根の試験 (prefix が空白で終わる) は字下げの無いものだけ (字下げのものは macro が作るモジュールの中)。
        // `mod tests {` の中の試験は字下げしてある。字下げの無い行は、文字列に書いたソースの例。
        if line.trim() != "#[test]" || (prefix.ends_with(' ') && line.starts_with(' ')) || (start > 0 && *line == "#[test]") {
            continue;
        }
        let next = lines.get(at.saturating_add(1)).map_or("", |next| next.trim());
        let Some(name) = next.strip_prefix("fn ").and_then(|rest| rest.split('(').next()) else { continue };
        // 宣言マクロの型紙の名前 (`$name`) は試験の名前でない。
        if name.starts_with('$') {
            continue;
        }
        let wanted = format!("{prefix}{name}");
        if !listed.contains(&wanted.as_str()) {
            report.add(path, at.saturating_add(2), format!("試験 {wanted} が {TESTS_TXT} に無い"));
        }
    }
}

/// CI の一つの試験の上限 (手元の 30 秒の三倍)。
const CI_LIMIT: &str = "slow-timeout = { period = \"10s\", terminate-after = 9 }";

/// 全ての規則の壊し方を一つのプロセスで確かめる試験の、CI の上限 (手元の 50 秒の四倍余り。壊し方が増えるほど長くなり、90 秒では遅い
/// 機械で時間切れになった)。
const CI_BREAKAGES: &str = "\n[[profile.ci.overrides]]\nfilter = \"package(sake-lint) & test(=tests::every_rule_detects_each_of_its_breakages)\"\nslow-timeout = { period = \"10s\", terminate-after = 24 }\n";

/// 試験の時間の予算: 一つの試験の上限、全体の予算、走る試験の一覧。
pub fn test_budget(repo: &Repo, report: &mut Report) {
    let nextest = repo.text(NEXTEST);
    for profile in ["[profile.default]", "[profile.ci]", "[profile.mutants]"] {
        let section = nextest.split(profile).nth(1).map_or("", |rest| rest.split("\n[").next().unwrap_or(""));
        if !section.contains("terminate-after") {
            report.add(NEXTEST, 1, format!("{profile} に一つの試験の上限 (slow-timeout の terminate-after) が無い"));
        }
        // CI の機械の速さの差 (二倍) で、手元の上限に収まる試験を落とさない。
        if profile == "[profile.ci]" && !section.contains(CI_LIMIT) {
            report.add(NEXTEST, 1, format!("{profile} の一つの試験の上限が `{CI_LIMIT}` でない (遅い機械に当たると、正しい試験が時間切れになる)"));
        }
        // CPU の数より多く並べると、CPU を使う試験が互いを遅くする (CI で 6 つ並べて 56 秒から 99 秒)。
        if section.contains("test-threads") {
            report.add(NEXTEST, 1, format!("{profile} が test-threads を変えている (CPU の数のまま並べる)"));
        }
    }
    if !nextest.contains(CI_BREAKAGES) {
        report.add(NEXTEST, 1, "規則の壊し方を全て確かめる試験に、CI の自分の上限 (terminate-after = 24) が無い (全てを確かめ直す PR が遅い機械で時間切れになる)");
    }
    let script = repo.text(TEST_SH);
    if !script.contains("cargo nextest run \"${packages[@]}\" --locked --profile ci") {
        report.add(TEST_SH, 1, "試験は cargo nextest の ci の表で動かす");
    }
    // 二つの受け持ちが合わせて全ての crate になり、CI が両方を動かす。
    for (part, packages) in TEST_PARTS {
        if !script.lines().any(|line| line.trim() == format!("{part}) packages=({packages}) ;;")) {
            report.add(TEST_SH, 1, format!("{part} の受け持ちが `{packages}` でない (二つ合わせて全ての crate を試す)"));
        }
        if !repo.text(CI).lines().any(|line| line.trim_end().ends_with(&format!("run: {TEST_SH} {part}"))) {
            report.add(CI, 1, format!("CI に {TEST_SH} {part} を走らせるジョブが無い"));
        }
    }
    // 正しさの試験は全体の時間で落とさない (時間で落とすのは一つの試験の上限だけ)。速さは性能のゲートが測る。
    for (at, line) in script.lines().enumerate() {
        let compares = [" -gt ", " -ge ", " -lt ", " -le ", " > ", " < "].iter().any(|op| line.contains(op));
        if compares && (line.contains("elapsed") || line.contains("SECONDS")) {
            report.add(TEST_SH, at.saturating_add(1), "正しさの試験を全体の時間で落としている (速さは scripts/ci/bench.sh が比べる条件を揃えて測る)");
        }
    }
    let ci = repo.text(CI).replace("\r\n", "\n");
    if !ci.contains("run: scripts/ci/bench.sh") {
        report.add(CI, 1, "CI に性能のゲート (scripts/ci/bench.sh) が無い: 速さの退行を判定する所が無い");
    }
    listed_tests(repo, report);
    fast_tests(repo, report);
}

/// ワークスペースの表。
pub(crate) const WORKSPACE_TOML: &str = "Cargo.toml";
/// 試験が何千万回も呼ぶ、突き合わせの相手の crate と、壊し方ごとにリポジトリ全体を解き直すリンター
/// (試験でも最適化する。リンターを外すと壊し方の試験が CI で 30 秒を超える)。
const HOT_DEV_DEPS: [&str; 4] = ["iced-x86", "sake-lint", "syn", "proc-macro2"];
/// 翻訳したブロックを動かす実行器の crate (命令ごとに互いを呼ぶ)。一つでも [`INTERPRETER_PROFILE`] から漏れると、翻訳した試験が
/// 数倍遅くなり、遅い CI の機械で一つの試験の上限を超える。
const INTERPRETER: [&str; 3] = ["wasmi", "wasmi_core", "wasmi_ir"];
/// 実行器の作り方: 最適化し、自己検査を外し、単位をまたぐ呼び出しを埋め込めるように一つの単位で作る。
const INTERPRETER_PROFILE: &str = "opt-level = 2\ndebug-assertions = false\ncodegen-units = 1\n";
/// 実行器の release の作り方。
const INTERPRETER_UNIT: &str = "codegen-units = 1\n";
/// z3 への問いの終わり (ビット列用の解き方 qfbv)。
const SMT_CHECK: &str = "const CHECK: &str = \"(check-sat-using qfbv)\\n\";";
/// z3 を呼ぶ試験の道具。
pub(crate) const SMT_HARNESS: &str = "crates/sake-ssa/tests/ssa/harness.rs";
/// 問いを CPU の数に分ける所。
const SMT_SPLIT: &str = "queries.chunks(size).map(|chunk| scope.spawn(|| z3_one(chunk)))";

/// 試験の時間の予算を守る作り: 突き合わせの相手の crate を試験でも最適化し、z3 の問いはビット列用の
/// 解き方 (qfbv) で解かせ、CPU の数に分けて並べる (外すと CI の試験が予算を超える)。
fn fast_tests(repo: &Repo, report: &mut Report) {
    let workspace = repo.text(WORKSPACE_TOML).replace("\r\n", "\n");
    for name in HOT_DEV_DEPS {
        if !workspace.contains(&format!("[profile.test.package.{name}]\nopt-level = 2")) {
            report.add(WORKSPACE_TOML, 1, format!("{name} を試験で最適化していない ([profile.test.package.{name}] の opt-level = 2)"));
        }
    }
    for name in INTERPRETER {
        if !workspace.contains(&format!("[profile.test.package.{name}]\n{INTERPRETER_PROFILE}")) {
            report.add(WORKSPACE_TOML, 1, format!("{name} を試験で速い形に作っていない ([profile.test.package.{name}] の opt-level = 2・debug-assertions = false・codegen-units = 1)"));
        }
        if !workspace.contains(&format!("[profile.release.package.{name}]\n{INTERPRETER_UNIT}")) {
            report.add(WORKSPACE_TOML, 1, format!("{name} を release で一つの単位で作っていない (命令を読む関数を輪に埋め込めず、体験版と性能の数が 4 倍重くなる。[profile.release.package.{name}] の codegen-units = 1)"));
        }
    }
    let smt = repo.text(crate::ssa::SMT_RS);
    if !smt.contains(SMT_CHECK) {
        report.add(crate::ssa::SMT_RS, 1, format!("z3 への問いの終わりがビット列用の解き方 (qfbv) でない (`{SMT_CHECK}`)"));
    }
    for (path, text) in repo.under(crate::ssa::SSA_SRC, ".rs") {
        for (at, line) in text.lines().enumerate() {
            if line.contains("(check-sat)") {
                report.add(path, at.saturating_add(1), "z3 への問いを (check-sat) で終えている: CHECK (qfbv) を使う");
            }
        }
    }
    if !repo.text(SMT_HARNESS).contains(SMT_SPLIT) {
        report.add(SMT_HARNESS, 1, "z3 への問いを CPU の数に分けて並べて解かせていない");
    }
}

/// 規則 test-budget と、それが検出しなければならない壊し方。
pub(crate) const TEST_BUDGET: Rule = Rule {
    id: "test-budget",
    kind: crate::Kind::Ledger,
    about: "試験は一つずつの上限の下で動き (正しさの試験を全体の時間で落とさず、速さは性能のゲートが測る)、docs/tests.txt の試験が全て実在し (結合試験は書いた binary のファイルに)、どの crate の #[test] も docs/tests.txt にある (走った試験の集まりとの照合は scripts/ci/test.sh)。突き合わせの相手の crate とリンターと、翻訳を動かす wasmi の crate は試験でも最適化し、z3 の問いはビット列用の解き方 (qfbv) で CPU の数に分けて解かせる",
    check: test_budget,
    breaks: &[
        |repo| repo.edit(".config/nextest.toml", |text| text.replacen("slow-timeout = { period = \"10s\", terminate-after = 3 }", "slow-timeout = \"10s\"", 1)),
        |repo| repo.edit(".config/nextest.toml", |text| text.replace("terminate-after = 9", "terminate-after = 3")),
        |repo| repo.edit(".config/nextest.toml", |text| text.replace("terminate-after = 24", "terminate-after = 9")),
        |repo| repo.append("scripts/ci/test.sh", "if [ \"$elapsed\" -gt 60 ]; then\n    exit 1\nfi\n"),
        |repo| repo.append("scripts/ci/test.sh", "(( SECONDS > 90 )) && exit 1\n"),
        |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/bench.sh", "run: echo bench")),
        |repo| repo.edit(".config/nextest.toml", |text| text.replacen("[profile.ci]\n", "[profile.ci]\ntest-threads = 8\n", 1)),
        |repo| repo.edit(".config/nextest.toml", |text| text.replacen("[profile.mutants]\nslow-timeout = { period = \"10s\", terminate-after = 3 }", "[profile.mutants]\nslow-timeout = \"10s\"", 1)),
        |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("cargo nextest run \"${packages[@]}\" --locked --profile ci", "cargo test --workspace")),
        |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("--exclude sake-lint)", "--exclude sake-lint --exclude sake-wasm)")),
        |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/test.sh lint", "run: true")),
        |repo| repo.edit(TESTS_TXT, |_| String::new()),
        |repo| repo.edit(TESTS_ARM64, |_| String::new()),
        |repo| repo.edit(ARM64_SH, |text| text.replace("diff docs/tests-arm64.txt -", "cat")),
        |repo| repo.append(TESTS_TXT, "sake-linux::arm64 arm64::native::this_machine_answers_like_sake\n"),
        |repo| repo.append(TESTS_TXT, "sake-linux::files record::native::this_arm_machine_is_recorded\n"),
        |repo| repo.edit("crates/sake/tests/reclaim.rs", |text| text.replace(&["fn a_reused_host", "_does_not_give_an_old_completion_to_a_new_run("].concat(), "fn renamed(")),
        |repo| repo.edit(TESTS_TXT, |text| format!("zzz last\n{text}")),
        |repo| repo.edit(TESTS_TXT, |text| text.replace("sake::translated_api translated_api::the_muldiv_scenario", "sake::translated translated_api::the_muldiv_scenario")),
        |repo| repo.append("crates/sake/tests/atoms.rs", "#[test]\nfn new_scenario_not_listed() {}\n"),
        |repo| repo.append("crates/sake-linux/src/areas/tests.rs", "#[test]\nfn a_unit_test_not_listed() {}\n"),
        |repo| repo.append("crates/sake-linux/tests/run.rs", "#[test]\nfn an_integration_test_not_listed() {}\n"),
        |repo| repo.append("crates/sake/tests/exportsdm.rs", "#[test]\nfn root_test_not_listed() {}\n"),
        |repo| repo.append("crates/sake/tests/window.rs", "#[test]\nfn not_listed() {}\n"),
        |repo| repo.edit("crates/sake-raster/src/pixels.rs", |text| text.replace("    fn masks_from_words_take_contiguous_fields(", "    fn masks_renamed_and_not_listed(")),
        |repo| repo.append("crates/sake-image/src/convert/tests.rs", "#[test]\nfn not_listed() {}\n"),
        |repo| repo.edit("crates/sake-cli/src/linux/input.rs", |text| text.replace("fn random_bytes_differ(", "fn random_bytes_not_listed(")),
        |repo| repo.edit("crates/sake/src/win/kernel32/nls/tests.rs", |text| text.replace("fn the_table_matches_the_golden(", "fn the_table_not_listed(")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("[profile.test.package.iced-x86]\nopt-level = 2", "[profile.test.package.iced-x86]\nopt-level = 0")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("[profile.test.package.sake-lint]\nopt-level = 2\n", "")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("[profile.test.package.wasmi_ir]\nopt-level = 2\n", "[profile.test.package.wasmi_ir]\n")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("[profile.test.package.wasmi_core]\nopt-level = 2\ndebug-assertions = false\n", "[profile.test.package.wasmi_core]\nopt-level = 2\n")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("codegen-units = 1\n[profile.test.package.wasmi_ir]", "[profile.test.package.wasmi_ir]")),
        |repo| repo.edit(WORKSPACE_TOML, |text| text.replace("[profile.release.package.wasmi_ir]\ncodegen-units = 1\n", "")),
        |repo| repo.edit(crate::ssa::SMT_RS, |text| text.replace("float::asked(&out, CHECK)", "float::asked(&out, \"(check-sat)\\n\")")),
        |repo| repo.edit(SMT_HARNESS, |text| text.replace("queries.chunks(size)", "queries.chunks(queries.len().max(1))")),
    ],
};

/// 自己試験の壊し方。
pub(crate) const BREAKS: &[fn(&mut Repo)] = &[
        |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/flux.sh", "run: echo flux")),
        |repo| repo.edit(FLUX_SH, |text| text.replace("RUSTFLAGS=\"-L $lib\" cargo flux \"${packages[@]}\"", "for name in \"${crates[@]}\"; do RUSTFLAGS=\"-L $lib\" cargo flux -p \"$name\"; done")),
        |repo| repo.edit(FLUX_SH, |text| text.replace(&["s/^    if count == 0 {$/    if count == 3", "2 {/"].concat(), "s/    let count = count % 32;/    let count = count \\& 31;/")),
        |repo| repo.edit(CPU_MANIFEST, |text| text.replace("[package.metadata.flux]\nenabled = true", "[package.metadata.flux]\nenabled = false")),
        |repo| repo.edit(SAKE_MANIFEST, |text| text.replace("[package.metadata.flux]\nenabled = true", "[package.metadata.flux]\nenabled = false")),
        |repo| repo.edit("crates/sake-wasmi/Cargo.toml", |text| text.replace("\n[package.metadata.flux]\nenabled = true\n", "\n")),
        |repo| repo.edit("crates/sake-jit/src/lib.rs", |text| text.replace(FLUX_CORE, "")),
        |repo| repo.edit("crates/sake-cli/src/main.rs", |text| text.replace(FLUX_CORE, "")),
        |repo| repo.append(VM_RS, &["#[flux_rs::tru", "sted]\nfn unchecked() {}"].concat()),
        |repo| repo.append("crates/sake-mem/src/mem.rs", &["pub struct Held(Box<d", "yn sake_guestmem::region::Region>);"].concat()),
        |repo| repo.append("crates/sake-guestmem/src/region.rs", &["pub fn shared(r: VecRegion) -> std::rc::Rc<d", "yn Region> { std::rc::Rc::new(r) }"].concat()),
        |repo| repo.edit("crates/sake/src/win/user32/cursor.rs", |text| text.replacen("#[derive(Debug, PartialEq, Eq)]\npub struct Cursor {", "#[derive(Clone, Debug, PartialEq, Eq)]\npub struct Cursor {", 1)),
        |repo| repo.edit("crates/sake-node/src/host.rs", |text| text.replace("if matches!(stream, Stream::Out)\n            && let Device::Bench(bench) = &mut self.device\n", &["if let (Stream::Out, Device::Bench(bench)) = (stream, &mu", "t self.device)\n"].concat())),
        |repo| repo.edit("crates/sake/src/run/sample.rs", |text| text.replacen("    match bus.load(addr, &mut word) {\n        Ok(()) => Some(u32::from_le_bytes(word)),\n        Err(_) => None,\n    }", &["    bus.load(addr, &mut word)", ".ok()?;\n    Some(u32::from_le_bytes(word))"].concat(), 1)),
        |repo| repo.edit("crates/sake-mem/src/mem.rs", |text| text.replacen("        let placed = match region.reserve(end) {", &["        let placed = match at.checked_add(len).map(|end| reg", "ion.reserve(end)).unwrap_or(Err(RegionFull)) {"].concat(), 1)),
        |repo| repo.edit("crates/sake/src/run/metered.rs", |text| text.replacen("        match self.executor.meter() {\n            Some(meter) => meter.sampling(),\n            None => None,\n        }", &["        self.executor.meter()", ".and_then(|meter| meter.sampling())"].concat(), 1)),
];
