//! 選んだ試験・証明・篩型の検査を走らせる。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sake_ci::{again::Again, broken, flux};
use sake_ci::map::{ARTIFACT, Map, Test, latest};
use sake_ci::pick::Choice;
use sake_ci::proof::{self, CProof, Proof};
use sake_ci::suite::{self, Batch, Part, Picked};
use sake_guestbuild::tool::{at, fresh, output, read, remove, write};
use sake_guestbuild::{each, run};

use crate::git;
pub(crate) mod node;
mod share;
pub use share::Share;

/// 毎朝の run が作る、試験の通る関数の表。
pub const MAP: &str = "target/maps/tests.json";

/// 表が無ければ、main の run が残した一番新しいものを取ってくる。どこにも無ければ、警告して全ての試験を選ばせる。
///
/// # Errors
///
/// GitHub の API か展開が失敗した (黙って全ての試験に変えると、順番待ちが延びるまで誰も気づかない)。
pub fn fetch_map() -> Result<bool, String> {
    if Path::new(MAP).is_file() {
        return Ok(true);
    }
    let repo = std::env::var("GITHUB_REPOSITORY").map_err(|error| format!("GITHUB_REPOSITORY: {error}"))?;
    let api = |path: String| output(Command::new("gh").args(["api", &format!("repos/{repo}/actions/{path}")]));
    let list = api(format!("artifacts?name={ARTIFACT}&per_page=100"))?;
    let Some(id) = latest(&String::from_utf8_lossy(&list))? else {
        println!("::warning::main の run が残した試験の表が無い。全ての試験を走らせる (maps.yml で作り直す)");
        return Ok(true);
    };
    let zip = Path::new("target/maps.zip");
    fs::create_dir_all("target").map_err(at(Path::new("target")))?;
    fs::write(zip, api(format!("artifacts/{id}/zip"))?).map_err(at(zip))?;
    run(Command::new("unzip").args(["-o", "-q", "target/maps.zip", "-d", "target/maps"]))?;
    Ok(true)
}

/// 表。無ければ、全ての試験を走らせる。
pub fn map() -> Result<Option<Map>, String> {
    let path = Path::new(MAP);
    if !path.is_file() {
        println!("{MAP} が無いので、全ての試験を選ぶ");
        return Ok(None);
    }
    serde_json::from_str(&read(path)?).map(Some).map_err(|error| format!("{MAP}: {error}"))
}

fn cargo(args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command.args(args);
    command
}

/// 名前が `binary` に合う実行ファイルの試験を選んだか。
fn picks(chosen: &Choice<Picked>, binary: impl Fn(&str) -> bool) -> bool {
    match chosen {
        Choice::All => true,
        Choice::Some(picked) => picked.known.iter().map(|Test { binary, .. }| binary).chain(picked.fresh.iter().map(|(name, _)| name)).any(|name| binary(name)),
    }
}

/// `chosen` の試験を作る cargo のコマンド。
fn build(chosen: &Choice<Picked>, args: &[&str], batch: &[String]) -> Result<Command, String> {
    // 変えた所の作り直しでは、LLVM が sake を最適化するのが一番長い。全ての試験を走らせるときだけ最適化する。
    let level = if *chosen == Choice::All { "profile.test.package.sake.opt-level=2" } else { "profile.test.package.sake.opt-level=0" };
    let mut command = cargo(args);
    command.args(["--locked", "--config", level]).args(batch);
    // build.rs の依存は、試験も使う同じ crate と別のものとして作る。分けないと、cargo は両方が使う run でだけ作り方を変え、ゲストを作る build.rs から
    // sake の全てまでもう一度作る。コードの分け方の数は、分けるためだけに既定 (256) と違う値にする。
    command.env("CARGO_PROFILE_TEST_BUILD_OVERRIDE_CODEGEN_UNITS", "255");
    if *chosen != Choice::All {
        // sake の単体試験は、ライブラリの中に作って一度にコンパイルする (crates/sake-unit)。
        command.env("RUSTC_WRAPPER", std::env::current_exe().map_err(|error| error.to_string())?);
    }
    Ok(command)
}

/// PR の試験がほぼ必ず作るもの (sake の単体試験と、ゲストの試験) を、走らせずに作る。main build が合流のたびに作り、途中結果を残す: 毎時の run の
/// 残すものは 1〜2 時間古く、PR の試験はほぼ全ての crate を作り直していた (変わったファイル 650 個、141 crate。2027-01-02)。
pub fn warm() -> Result<bool, String> {
    let fresh = ["sake", "sake::guests"].map(|binary| (binary.to_owned(), Part::Whole));
    let chosen = Choice::Some(Picked { fresh: fresh.into(), ..Picked::default() });
    crate::fonts::placed(false)?;
    for batch in match &chosen {
        Choice::All => Vec::new(),
        Choice::Some(picked) => picked.batches(),
    } {
        run(&mut build(&chosen, &["nextest", "run", "--no-run"], &batch.build.into_iter().collect::<Vec<_>>())?)?;
    }
    Ok(true)
}

/// リンターを除く試験を走らせる。`base` があれば、そこからの変更に関わるものだけ。
///
/// 時間で落とすのは一つの試験の上限 (.config/nextest.toml。止まった試験を見つける) だけ。速さの退行は `sake-ci bench` が条件を揃えて測る。
pub fn tests(base: Option<&str>, share: Share) -> Result<bool, String> {
    let (chosen, documents) = match base {
        None => (Choice::All, vec!["--workspace".to_owned(), "--exclude=sake-lint".to_owned()]),
        Some(base) => {
            let change = git::change(base)?;
            let mut documents: Vec<String> = suite::documented(&change).into_iter().map(|name| format!("--package={name}")).collect();
            if documents.iter().any(|name| name == "--package=sake") {
                documents.push("--features=sake/unit".to_owned());
            }
            (Again::parsed(&std::env::var("SAKE_AGAIN").unwrap_or_default()).tests_added(suite::select(&change, map()?.as_ref(), &git::repo()?, sake_ci::reach::Reach::of(&std::env::var("GITHUB_EVENT_NAME").unwrap_or_default()))?), documents)
        }
    };
    let batches = match &chosen {
        Choice::All => vec![Batch { build: BTreeSet::from(["--workspace".to_owned(), "--exclude=sake-lint".to_owned()]), filters: Vec::new() }],
        Choice::Some(picked) => picked.batches(),
    };
    if picks(&chosen, |_| true) {
        crate::fonts::placed(false)?;
    }
    // 本物の Linux と比べる試験は、musl を結合したゲストを rustc で作る。
    if picks(&chosen, |binary| binary == "sake-linux::native") {
        run(Command::new("rustup").args(["target", "add", "i686-unknown-linux-musl", "x86_64-unknown-linux-musl"]))?;
    }
    let wasm = node::prepared(&chosen)?;
    let built = |args: &[&str], batch: &[String]| build(&chosen, args, batch);
    let listed = |batch: &Batch| batch.build.iter().cloned().collect::<Vec<_>>();
    for batch in &batches {
        run(&mut built(&["nextest", "run", "--no-run"], &listed(batch))?)?;
    }
    let mut passed = true;
    for batch in &batches {
        let mut command = built(&["nextest", "run", "--profile", "ci", "--no-tests=pass", "--partition", &format!("hash:{}/{}", share.at, share.count)], &listed(batch))?;
        if let Some(path) = &wasm { command.env("SAKE_TEST_WASM", path); }
        passed &= command.args(&batch.filters).status().map_err(|error| format!("cargo nextest: {error}"))?.success();
    }
    if share.at == 1 && !documents.is_empty() {
        passed &= built(&["test", "--doc"], &documents)?.status().map_err(|error| format!("cargo test: {error}"))?.success();
    }
    Ok(passed)
}

/// 一つの証明の時間の上限 (秒)。
const LIMIT: &str = "300";
/// 同時に解く証明の数。CI の runner は 4 CPU・16 GB で、重い証明が重なると合わせて 10 GB ほど使う。
const JOBS: &str = "4";
/// 一つの証明を解く cbmc のアドレス空間の上限 (バイト)。超えた証明は、runner ごと落とさずに自分の名前で失敗する。
const ROOM: u64 = 6 << 30;
/// 証明をコンパイルする間の上限。sake の 1,500 個の証明を一度に作ると 9 GB 使う。
const COMPILER_ROOM: u64 = 12 << 30;

/// crate `package` の証明を扱う cargo kani。assert ごとに届くかを調べる検査は切る: 証明の成否に関わらず、届くたびに反例の道筋を書き出す時間が、解く
/// 時間より長い。途中結果を引き継ぐビルドの設定のうち、Kani のコンパイラーが使わないものは外す。
fn kani(package: &str, room: u64) -> Command {
    let mut command = Command::new("prlimit");
    command.arg(format!("--as={room}")).args(["cargo", "kani", "-p", package, "-Z", "stubbing", "-Z", "unstable-options", "--no-assertion-reach-checks"]);
    command.env_remove("CARGO_INCREMENTAL").env_remove("RUSTC_WRAPPER");
    command
}

/// 証明 `names` だけを選ぶ旗。見つからない名前があれば、cargo kani が落ちる。
fn only(names: &[&str]) -> Vec<String> {
    std::iter::once("--exact".to_owned()).chain(names.iter().map(|name| format!("--harness={name}"))).collect()
}

/// crate ごとの、証明の名前。
fn grouped(proofs: &[Proof]) -> BTreeMap<&str, Vec<&str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for proof in proofs {
        found.entry(&proof.package).or_default().push(&proof.name);
    }
    found
}

/// crate ごとに一つの証明だけをコンパイルする。main の run がその途中結果を残し、PR は依存と変えていない crate を作り直さない。
pub fn proofs_built() -> Result<bool, String> {
    let all: Vec<Proof> = proof::proofs(&git::repo()?).into_iter().collect();
    for (package, names) in grouped(&all) {
        run(kani(package, COMPILER_ROOM).args(only(names.get(..1).unwrap_or(&names))).arg("--only-codegen"))?;
    }
    Ok(true)
}

/// Kani に同梱の CBMC。
fn cbmc() -> Result<PathBuf, String> {
    let home = std::env::var_os("KANI_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".kani"))).ok_or_else(|| "ホームのディレクトリが無い".to_owned())?;
    let versions = fs::read_dir(&home).map_err(at(&home))?.filter_map(|entry| Some(entry.ok()?.path().join("bin/cbmc"))).filter(|path| path.is_file()).collect::<Vec<_>>();
    <[PathBuf; 1]>::try_from(versions).map(|[path]| path).map_err(|found| format!("Kani に同梱の cbmc が一つに決まらない (cargo kani setup): {found:?}"))
}

/// C の証明を、展開しきったことも確かめて解く (32 ビットの x86。名前の終わりが 64.c のファイルは x86-64 の Windows の幅)。
fn solved(cbmc: &Path, proof: &CProof) -> Result<(), String> {
    let width: &[&str] = if proof.path.ends_with("64.c") { &["--arch", "x86_64", "--os", "linux", "--LLP64"] } else { &["--i386-linux"] };
    let checks = ["--unwinding-assertions", "--bounds-check", "--pointer-check", "--signed-overflow-check", "--pointer-overflow-check", "--div-by-zero-check"];
    let mut command = Command::new("timeout");
    command.arg(LIMIT).arg(cbmc).arg(&proof.path).args(width).args(["--function", &proof.name, "--unwind", &proof.unwind.to_string()]).args(checks);
    let done = command.output().map_err(|error| format!("cbmc: {error}"))?;
    if done.status.success() {
        println!("ok        {}", proof.name);
        return Ok(());
    }
    // 成功した検査の行は千を超えるので、出さない。
    let shown: Vec<String> = String::from_utf8_lossy(&done.stdout).lines().filter(|line| !line.is_empty() && !line.ends_with(": SUCCESS")).map(str::to_owned).collect();
    Err(format!("C の証明 {} が失敗した ({}、上限 {LIMIT} 秒)\n{}", proof.name, done.status, shown.iter().skip(shown.len().saturating_sub(100)).map(String::as_str).collect::<Vec<_>>().join("\n")))
}

/// 証明を解く。`base` があれば、そこからの変更に関わるものだけ。
pub fn proofs(base: Option<&str>, share: Share) -> Result<bool, String> {
    let repo = git::repo()?;
    let every = proof::proofs(&repo);
    let (chosen, c) = match base {
        None => (every.clone(), proof::c_proofs(&repo)?),
        Some(base) => {
            let change = git::change(base)?;
            let chosen = match proof::select(&change, &repo, &git::sources(&change, &repo)?) {
                Choice::All => every.clone(),
                Choice::Some(chosen) => chosen,
            };
            (chosen, proof::select_c(&change, &repo)?)
        }
    };
    let mut failed = Vec::new();
    for (package, names) in grouped(&share.of(chosen)) {
        // crate ごとに、証明を一度にコンパイルしてから並べて解く。証明ごとに呼ぶと、そのたびに crate 全体をコンパイルし直す。
        let picked = if names.len() == every.iter().filter(|proof| proof.package == package).count() { Vec::new() } else { only(&names) };
        run(kani(package, COMPILER_ROOM).args(&picked).arg("--only-codegen"))?;
        failed.extend(run(kani(package, ROOM).args(&picked).args(["--jobs", JOBS, "--output-format", "terse", "--harness-timeout", LIMIT])).err());
    }
    let c = share.of(c);
    if !c.is_empty() {
        let cbmc = cbmc()?;
        failed.extend(each(&c, |proof| solved(&cbmc, proof)).err());
    }
    for why in &failed {
        eprintln!("{why}");
    }
    Ok(failed.is_empty())
}

/// 途中結果を作った検査器の印。
const CHECKER: &str = "target/flux/checker";

/// 篩型を検査する。`base` があれば、そこから変えたソースだけ。全てを検査するときは、検査器が本物の誤りを見つけられることも確かめる。
pub fn refinements(base: Option<&str>) -> Result<bool, String> {
    let repo = git::repo()?;
    let chosen = match base {
        None => Choice::All,
        Some(base) => git::refined(base, &repo)?,
    };
    let (packages, flags) = match &chosen {
        Choice::All => (flux::packages(&repo)?, ""),
        Choice::Some(checked) => (checked.packages.clone(), checked.flags.as_str()),
    };
    if packages.is_empty() {
        println!("変えたソースのある crate に、Flux で検査するものは無い");
        return Ok(true);
    }
    let home = std::env::var_os("FLUX_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".flux"))).ok_or_else(|| "ホームのディレクトリが無い".to_owned())?;
    let sysroot = home.join("sysroot");
    let about = sysroot.join("sysroot.toml");
    let installed = read(&about).map_err(|why| format!("Flux が入っていない ({why})。入れ方は .github/actions/flux/action.yml"))?;
    let pinned = read(Path::new("Cargo.toml"))?;
    let revision = pinned.lines().find_map(|line| line.strip_prefix("flux-rs = ")?.split("rev = \"").nth(1)?.split('"').next()).ok_or_else(|| "Cargo.toml に flux-rs の固定した revision が無い".to_owned())?;
    if !installed.contains(revision) {
        return Err(format!("入っている Flux が、Cargo.toml の固定した {revision} でない。入れ方は .github/actions/flux/action.yml"));
    }
    // 途中結果は、作った検査器でしか読めない。同じ revision でも作り直すとライブラリの番号が変わり、cargo はそれを知らないので、検査器が違えば捨てる。
    let driver = String::from_utf8_lossy(&output(Command::new("git").args(["hash-object", "--no-filters"]).arg(sysroot.join("bin/flux-driver")))?).into_owned();
    if read(Path::new(CHECKER)).ok().as_deref() != Some(driver.as_str()) {
        fresh(Path::new("target/flux"))?;
        write(Path::new(CHECKER), &driver)?;
    }
    let path = std::env::join_paths(std::iter::once(sysroot.join("bin")).chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths))).map_err(|error| error.to_string())?;
    let checker = |packages: &[String]| {
        let mut command = cargo(&["flux"]);
        command.args(packages.iter().map(|name| format!("-p{name}"))).env("PATH", &path);
        // kome は `cfg(flux)` のときだけ Flux の標準ライブラリの篩型 (flux_core) を読む。その置き場を渡す。検査器は増分ビルドを受けない。
        command.env("RUSTFLAGS", format!("-L {}", sysroot.join("lib").display())).env("CARGO_INCREMENTAL", "0").env_remove("RUSTC_WRAPPER");
        command
    };
    // 選んだ crate を一度に検査する。分けて呼ぶと、選んだ crate ごとに依存の features の組が変わり、共通の依存を何度も検査し直す。
    let given = std::env::var("FLUXFLAGS").unwrap_or_default();
    run(checker(&packages).envs(flux::jobs(&packages, &repo).map(|jobs| ("CARGO_BUILD_JOBS", jobs))).env("FLUXFLAGS", format!("{given} {flags}")))?;
    if chosen == Choice::All { refused(&checker(&["sake-cpu".to_owned()])) } else { Ok(true) }
}

/// 検査器が本物の誤りを見つけることの確認: 壊した写し ([`broken`]) の桁あふれを、`check` は指摘しなければならない。
fn refused(check: &Command) -> Result<bool, String> {
    let copy = PathBuf::from("target/flux-break");
    remove(&copy)?;
    run(Command::new("git").args(["worktree", "prune"]))?;
    run(Command::new("git").args(["worktree", "add", "--quiet", "--detach"]).arg(&copy))?;
    let alu = copy.join(broken::ALU);
    let broken = broken::broken(&read(&alu)?).ok_or_else(|| format!("{} に壊す関数が無い", broken::ALU))?;
    write(&alu, &broken)?;
    let mut command = Command::new(check.get_program());
    command.args(check.get_args()).envs(check.get_envs().filter_map(|(name, value)| Some((name, value?)))).env_remove("RUSTC_WRAPPER").current_dir(&copy).env("CARGO_TARGET_DIR", "target");
    let done = command.output().map_err(|error| format!("cargo flux: {error}"))?;
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    run(Command::new("git").args(["worktree", "remove", "--force"]).arg(&copy))?;
    if done.status.success() || !said.contains("arithmetic operation may overflow") {
        return Err(format!("壊した写しの桁あふれを cargo flux が指摘しない\n{said}"));
    }
    println!("ok        壊した写しを cargo flux が拒んだ");
    Ok(true)
}

/// シェーダーを書き直した WGSL を Chrome の WebGPU で実行して、CPU の答えと比べる (`node/gpu.mjs`)。命令の並びと CPU の答えは
/// `sake-raster` の試験が一行で出す。ブラウザは `SAKE_CHROME` (既定は google-chrome)。
pub fn gpu() -> Result<bool, String> {
    let printed = output(Command::new("cargo").args(["test", "-q", "--locked", "-p", "sake-raster", "--lib", "cases_run_on_the_cpu", "--", "--nocapture"]))?;
    let printed = String::from_utf8_lossy(&printed);
    let cases = printed.split_once(GPU_CASES).and_then(|(_, rest)| rest.lines().next()).ok_or("試験が命令の並びを出さない")?;
    let path = Path::new("target/gpu-cases.json");
    write(path, cases)?;
    run(Command::new("node").arg("node/gpu.mjs").arg(path))?;
    Ok(true)
}

/// 試験の出力の中の、命令の並びの前の印。
const GPU_CASES: &str = "GPU-CASES ";

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use sake_ci::map::Test;
    use sake_ci::suite::Picked;

    /// `batch` の build の、syn (版ごと) の feature。
    fn syn_features(batch: &Batch) -> BTreeSet<(String, String)> {
        let mut command = Command::new(env!("CARGO"));
        command.args(["test", "--no-run", "--locked", "--unit-graph", "-Zunstable-options"]).args(&batch.build).env("RUSTC_BOOTSTRAP", "1");
        let done = command.output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let graph: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
        let units = graph["units"].as_array().unwrap().iter().filter(|unit| unit["target"]["name"] == "syn");
        units.map(|unit| (unit["pkg_id"].to_string(), unit["features"].to_string())).collect()
    }

    #[test]
    fn both_batches_build_syn_the_same_way() {
        let test = |binary: &str| Test { binary: binary.to_owned(), name: "x".to_owned() };
        let known = ["sake-gdi32", "sake-user32", "sake", "sake::guests", "sake::saves"].into_iter().map(test).collect();
        let batches = Picked { known, ..Picked::default() }.batches();
        // syn の feature が組で違うと、proc macro を使う全ての crate が組ごとに作られる (crates/sake-unit-macros/Cargo.toml)。
        let features: Vec<_> = batches.iter().map(syn_features).collect();
        assert_eq!(features.len(), 2);
        assert_eq!(features.first(), features.last());
    }
}
