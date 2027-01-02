//! 題名の画面までの台本の実行と、段ごとの比べ方。

use super::*;
use sake_mirror::fetch;

/// 体験版の場面。
enum Scene {
    /// 判定しない (理由は excluded.txt)。
    Excluded,
    /// sake の動かす台本。
    Program(String),
}

/// 体験版の場面を読む。形が正しくなければ理由。
fn scene(trial: &Trial) -> Result<Scene, String> {
    let dir = Path::new(SCENES).join(&trial.sha);
    let (excluded, plan) = (dir.join("excluded.txt").is_file(), dir.join("plan.txt"));
    if excluded {
        return if plan.exists() { Err(format!("判定しない体験版 {} に台本がある", trial.sha)) } else { Ok(Scene::Excluded) };
    }
    let program = plan::program(&read(&plan)?, &read(&dir.join("windows.txt"))?, &trial.screen);
    program.map(Scene::Program).map_err(|why| format!("{}: {why}", trial.sha))
}

/// 体験版が題名の画面に着くか。画面は成人向けのことがあるので、絵を書く口を持たない node/stage.mjs で動かす。
fn play(library: &Library, fonts: &Fonts, trial: &Trial, program: &str) -> Result<Reached, String> {
    let dir = absolute(Path::new(OUTPUTS).join("stages").join(&trial.sha))?;
    fresh(&dir)?;
    let (plan, report) = (dir.join("program.txt"), dir.join("report.txt"));
    write(&plan, program)?;
    let exe = library.copy(trial, "stages")?;
    let mut node = Command::new("timeout");
    node.args([&STAGE_SECONDS.to_string(), "node", "node/stage.mjs", WASM]).arg(&exe).arg(&fonts.0).arg(&plan).args([&trial.codepage, &trial.screen]).arg(&report);
    let status = logged(&mut node, &dir.join("run.log"))?;
    Library::discard(trial, "stages")?;
    // timeout は、時間が来て止めたときに 124 で終わる。
    if status.code() == Some(124) {
        return Ok(stage::timed_out(STAGE_SECONDS));
    }
    let text = if report.is_file() { read(&report)? } else { String::new() };
    stage::reached(&text).ok_or_else(|| format!("測定の報告が無いか途中で終わった ({})", dir.display()))
}

/// 題名の画面に着くか。判定しない体験版は台帳に載せず、合格にも不合格にも数えない。
pub fn stages(all: &[Trial], trials: &[&Trial], update: bool) -> Result<bool, String> {
    let mut programs = BTreeMap::new();
    for trial in all {
        if let Scene::Program(program) = scene(trial)? {
            programs.insert(trial.sha.as_str(), program);
        }
    }
    let judged: Vec<(&Trial, &String)> = trials.iter().filter_map(|trial| Some((*trial, programs.get(trial.sha.as_str())?))).collect();
    let ran: Vec<&Trial> = judged.iter().map(|(trial, _)| *trial).collect();
    let (fonts, library) = (Fonts::machine()?, Library::open(&ran)?);
    let reached = each(&ran, |trial| play(&library, &fonts, trial, programs.get(trial.sha.as_str()).ok_or("台本が無い")?))?;
    let path = Path::new(STAGES);
    let mut ledger = stage::ledger(&read(path)?)?;
    if update {
        ledger.extend(ran.iter().zip(&reached).map(|(trial, reached)| (trial.sha.clone(), reached.stage)));
        write(path, &stage::write_ledger(all.iter().map(|trial| trial.sha.as_str()), &ledger))?;
    }
    let mut fine = true;
    for unknown in ledger.keys().filter(|sha| !programs.contains_key(sha.as_str())) {
        fine = false;
        eprintln!("FAIL      {STAGES} の {unknown} は判定する体験版でない");
    }
    let mut rows = String::new();
    for (trial, Reached { stage, stopped }) in ran.iter().zip(&reached) {
        let want = ledger.get(&trial.sha).copied();
        let verdict = stage::verdict(want, *stage);
        let told = format!("{} {}: {} → {} ({stopped})", trial.sha, verdict.unwrap_or_else(|why| why), want.map_or("-", stage::Stage::name), stage.name());
        if verdict.is_ok() { println!("ok        {told}") } else { eprintln!("FAIL      {told}") }
        fine &= verdict.is_ok();
        rows.push_str(&format!("| {} | {} | {} |\n", trial.engine, stage.name(), told.replace('|', "\\|")));
    }
    tell("GITHUB_STEP_SUMMARY", &format!("| エンジン | 段 | 台帳との比べ |\n| --- | --- | --- |\n{rows}"))?;
    Ok(fine)
}

/// 置き場に無い体験版を、目録から落として置く。一覧の層と違うものを置いたら偽 (出したダイジェストを一覧に書いてコミットする)。
pub fn store(trials: &[Trial]) -> Result<bool, String> {
    let (store, scratch) = (Store::open("pull,push")?, Path::new("target/trials-store"));
    fs::create_dir_all(scratch).map_err(at(scratch))?;
    let mut pushed = String::new();
    for trial in trials {
        if let Some(layer) = &trial.layer
            && store.has(layer)?
        {
            println!("ok        {} は置き場にある", trial.sha);
            continue;
        }
        let cache = Path::new("target/mirror");
        let entries = fetch::entries(cache, false)?;
        let [entry] = sake_mirror::find(&entries, &trial.sha)[..] else {
            return Err(format!("{}: 目録で一つに絞れない", trial.sha));
        };
        let dir = fetch::extract(cache, entry, &fetch::download(cache, entry)?)?;
        if !dir.join(&trial.exe).is_file() {
            return Err(format!("{}: 実行ファイル {} が {} に無い", trial.sha, trial.exe, dir.display()));
        }
        let layer = store.push(&trial.sha, &dir, scratch)?;
        println!("{} を置いた ({layer})", trial.sha);
        if trial.layer.as_ref() != Some(&layer) {
            pushed.push_str(&format!("{}\t{layer}\n", trial.sha));
        }
    }
    if pushed.is_empty() {
        return Ok(true);
    }
    eprintln!("FAIL      {TRIALS} の layer の欄に書いてコミットする:\n{pushed}");
    tell("GITHUB_STEP_SUMMARY", &format!("## {TRIALS} に書く層のダイジェスト\n\n```\n{pushed}```\n"))?;
    Ok(false)
}
