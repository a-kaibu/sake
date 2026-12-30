//! 試験の通る関数の表 ([`Map`]) を、計測を入れた試験を実際に走らせて作る。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use sake_ci::map::{Map, Sources, Test};
use sake_ci::rustc::Sake;
use sake_ci::suite::NODE;
use sake_guestbuild::run;
use sake_guestbuild::tool::{at, output, read, remove, walk, write};

use crate::git;
use crate::run::MAP;

const TRIPLE: &str = "x86_64-unknown-linux-gnu";
/// 表を作れる、記録の欠けた試験 (落ちた試験) の割合の上限 (百分率)。一つの試験が落ちただけで表が古いままになり、全ての PR が選び過ぎた。
const MOST_MISSING: usize = 1;
/// 計測を入れた試験は遅い。止まった試験だけを見つける上限にする。
const CONFIG: &str = "[profile.map]\nslow-timeout = { period = \"60s\", terminate-after = 10 }\nfail-fast = false\nstatus-level = \"fail\"\nfinal-status-level = \"slow\"\n";
/// 記録の置き場を試験へ渡す環境変数。
const PLACE: &str = "SAKE_MAP_OUT";
/// llvm-profdata を試験へ渡す環境変数。
const TOOL: &str = "SAKE_MAP_PROFDATA";
/// 組の全ての試験の一覧と、試験の実行ファイルの名前。
const LISTED: &str = "listed.json";

/// 一つの試験の記録。
type Record = (Test, BTreeSet<String>);

/// nextest の一覧から、全ての試験と、実行ファイルの名前 -> 呼び名。
fn listed(text: &[u8]) -> Result<(Vec<Test>, BTreeMap<String, String>), String> {
    let list: serde_json::Value = serde_json::from_slice(text).map_err(|error| format!("nextest の一覧: {error}"))?;
    let suites = list.get("rust-suites").and_then(serde_json::Value::as_object).ok_or_else(|| "nextest の一覧に rust-suites が無い".to_owned())?;
    let (mut tests, mut programs) = (Vec::new(), BTreeMap::new());
    for (binary, suite) in suites {
        let path = suite.get("binary-path").and_then(serde_json::Value::as_str).and_then(|path| Path::new(path).file_name()?.to_str()).ok_or_else(|| format!("{binary} の binary-path が無い"))?;
        programs.insert(path.to_owned(), binary.clone());
        let cases = suite.get("testcases").and_then(serde_json::Value::as_object).into_iter().flatten();
        let matched = cases.filter(|(_, case)| case.pointer("/filter-match/status").and_then(serde_json::Value::as_str) == Some("matches"));
        tests.extend(matched.map(|(name, _)| Test { binary: binary.clone(), name: name.clone() }));
    }
    Ok((tests, programs))
}

/// 試験の組 `share` を、計測を入れて走らせ、試験ごとの記録を `place` に置く。
pub fn record(part: &str, place: &Path) -> Result<bool, String> {
    std::fs::create_dir_all(place).map_err(at(place))?;
    let place = place.canonicalize().map_err(at(place))?;
    let config = place.join("nextest.toml");
    write(&config, CONFIG)?;
    let sysroot = String::from_utf8_lossy(&output(Command::new("rustc").args(["--print", "sysroot"]))?).trim().to_owned();
    let tool = Path::new(&sysroot).join("lib/rustlib").join(TRIPLE).join("bin/llvm-profdata");
    if !tool.is_file() {
        return Err(format!("{} が無い (rustup component add llvm-tools)", tool.display()));
    }
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    // Wasm にして Node で動かす試験は、通った関数をこの計測では読めない。
    let outside = format!("not (package(sake-lint) or package({NODE}))");
    let nextest = |command: &str| {
        let mut nextest = Command::new("cargo");
        nextest.args(["nextest", command, "--workspace", "--exclude=sake-lint", "--locked", "--config=profile.test.package.sake.opt-level=2", "-E", &outside, "--config-file"]).arg(&config);
        nextest.env("RUSTC_WRAPPER", "").env("RUSTC_WORKSPACE_WRAPPER", &me).env("LLVM_PROFILE_FILE", "/dev/null").env("CARGO_PROFILE_TEST_DEBUG", "0").env("CARGO_TARGET_DIR", "target/map");
        nextest.env("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER", format!("{} traced", me.display())).env(TOOL, &tool).env(PLACE, &place);
        nextest
    };
    let list = listed(&output(nextest("list").args(["--message-format", "json"]))?)?;
    write(&place.join(LISTED), &serde_json::to_string(&list).map_err(|error| error.to_string())?)?;
    run(nextest("run").args(["--profile", "map", "--partition", &format!("hash:{part}")]))?;
    Ok(true)
}

/// nextest が試験の実行ファイルの代わりに起こす: 試験 `command` を一つ走らせて、通った関数の飾りの名前を書く。
pub fn traced(command: &[&str]) -> Result<bool, String> {
    let [program, args @ ..] = command else { return Err("試験の実行ファイルが無い".to_owned()) };
    let mut test = Command::new(program);
    test.args(args);
    let named = args.iter().skip_while(|arg| **arg != "--exact").nth(1);
    let Some(name) = named else { return Ok(test.status().map_err(at(Path::new(program)))?.success()) };
    let from = |name: &str| std::env::var_os(name).ok_or_else(|| format!("{name} が無い"));
    let place = from(PLACE)?;
    let place = Path::new(&place);
    let list = place.join(LISTED);
    let (_, programs): (Vec<Test>, BTreeMap<String, String>) = serde_json::from_str(&read(&list)?).map_err(|error| format!("{}: {error}", list.display()))?;
    let binary = Path::new(program).file_name().and_then(|name| programs.get(name.to_str()?)).ok_or_else(|| format!("一覧に無い実行ファイル: {program}"))?;
    let scratch = place.join(format!("scratch-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).map_err(at(&scratch))?;
    // 試験が起こした子の記録も、同じ試験に数える。
    let passed = test.env("LLVM_PROFILE_FILE", scratch.join("%p.profraw")).status().map_err(at(Path::new(program)))?.success();
    let mut functions = BTreeSet::new();
    let tool = from(TOOL)?;
    for raw in walk(&scratch)?.iter().filter(|path| path.extension().is_some_and(|kind| kind == "profraw")) {
        let shown = Command::new(&tool).args(["show", "--covered"]).arg(raw).output().map_err(at(Path::new(&tool)))?;
        functions.extend(String::from_utf8_lossy(&shown.stdout).split_whitespace().map(str::to_owned));
    }
    remove(&scratch)?;
    if passed {
        let record: Record = (Test { binary: binary.clone(), name: (*name).to_owned() }, functions);
        write(&place.join(format!("{}.reached", std::process::id())), &serde_json::to_string(&record).map_err(|error| error.to_string())?)?;
    }
    Ok(passed)
}

/// 記録 `places` を集めて表を書く。欠けた試験は表に無い試験になり、書いてあるファイルを変えた PR が選ぶ。
pub fn join(places: &[&str]) -> Result<bool, String> {
    let repo = git::repo()?;
    let sources = Sources::new(repo.files.keys().map(String::as_str));
    let mut keys: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut reached = BTreeMap::new();
    let mut all = BTreeSet::new();
    for path in places.iter().map(|place| walk(Path::new(place))).collect::<Result<Vec<_>, _>>()?.concat() {
        let broken = |error: serde_json::Error| format!("{}: {error}", path.display());
        if path.ends_with(LISTED) {
            let (tests, _): (Vec<Test>, BTreeMap<String, String>) = serde_json::from_str(&read(&path)?).map_err(broken)?;
            all.extend(tests);
        } else if path.extension().is_some_and(|kind| kind == "reached") {
            let (test, functions): Record = serde_json::from_str(&read(&path)?).map_err(broken)?;
            let found = functions.into_iter().filter_map(|symbol| keys.entry(symbol).or_insert_with_key(|symbol| sources.key(symbol)).clone()).collect::<BTreeSet<_>>();
            // 何も通らない試験は、計測が効いていないしるし。
            if !found.is_empty() {
                reached.insert(test, found);
            }
        }
    }
    let missing: Vec<&Test> = all.iter().filter(|test| !reached.contains_key(*test)).collect();
    println!("試験 {} 件、通った関数の記録の無い試験 {} 件", all.len(), missing.len());
    missing.iter().take(20).for_each(|test| println!("  {} {}", test.binary, test.name));
    if missing.len().saturating_mul(100) > all.len().saturating_mul(MOST_MISSING) {
        return Err(format!("記録の無い試験が多い (上限 {MOST_MISSING} %)"));
    }
    let text = serde_json::to_string(&Map::new(&reached)?).map_err(|error| error.to_string())?;
    std::fs::create_dir_all("target/maps").map_err(at(Path::new(MAP)))?;
    write(Path::new(MAP), &text)?;
    Ok(true)
}

/// 通常の Rust のベンチのコンパイルだけを、任意のキャッシュに通す。計測の flags や clippy はそのまま。
fn cache_for<'a>(command: &[&str], cache: Option<&'a std::ffi::OsStr>, traced: bool) -> Option<&'a std::ffi::OsStr> {
    cache.filter(|path| !path.is_empty() && !traced && command.first().is_some_and(|arg| Path::new(arg).file_stem().is_some_and(|name| name == "rustc")))
}

/// cargo が rustc の代わりに起こす (`RUSTC_WRAPPER`)。crate sake には [`Sake`] の旗を足す。
///
/// 表を作るとき ([`record`]) は、このリポジトリの crate だけに計測を入れる: 依存の wasmi にも入れると、sake-linux の照合の試験が 10 秒から 10 分を超えた。
pub fn compiled(command: &[&str]) -> Result<bool, String> {
    let sake = Sake::of(command);
    let [compiler, args @ ..] = sake.map_or(command, |sake| sake.compiler(command)) else { return Err("rustc が無い".to_owned()) };
    let cache = std::env::var_os("SAKE_BENCH_SCCACHE");
    let mut rustc = if let Some(cache) = cache_for(command, cache.as_deref(), std::env::var_os(PLACE).is_some()) {
        let mut cached = Command::new(cache);
        cached.arg(compiler);
        cached
    } else {
        Command::new(compiler)
    };
    rustc.args(args);
    if let Some(sake) = sake {
        rustc.args(sake.flags()).env("RUSTC_BOOTSTRAP", "sake");
    }
    if std::env::var_os(PLACE).is_some() {
        rustc.args(["-C", "instrument-coverage"]);
    }
    Ok(rustc.status().map_err(at(Path::new(compiler)))?.success())
}

#[cfg(test)]
mod tests {
    use super::cache_for;
    use std::ffi::OsStr;

    #[test]
    fn only_normal_rustc_uses_the_optional_bench_cache() {
        let cache = OsStr::new("/tmp/pinned-sccache");
        assert_eq!(cache_for(&["/bin/rustc", "--crate-name", "sake"], Some(cache), false), Some(cache));
        assert_eq!(cache_for(&["/bin/rustc"], None, false), None);
        assert_eq!(cache_for(&["/bin/rustc"], Some(OsStr::new("")), false), None);
        assert_eq!(cache_for(&["/bin/rustc"], Some(cache), true), None);
        assert_eq!(cache_for(&["/bin/clippy-driver", "/bin/rustc"], Some(cache), false), None);
        assert_eq!(cache_for(&[], Some(cache), false), None);
    }
}
