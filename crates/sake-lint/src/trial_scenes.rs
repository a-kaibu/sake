//! 体験版の題名の画面の判定が、全ての体験版に揃い、画面の絵を公開の場所へ出さないことを保つ。
//!
//! - docs/trials.tsv の体験版は、台本 plan.txt と Windows の記録 windows.txt と台帳の行を持つか、判定しない理由の
//!   excluded.txt だけを持つ (両方や片方だけは違反)。台帳に体験版でない行も無い。
//! - 台本は題名の画面で終わる (本編へ進む操作を書かない)。
//! - リポジトリと CI の成果物は公開なので、記録を撮る scripts/ci/trial_windows.py は画面の絵を書かず (最初の版は成人向けの
//!   画面の PNG を成果物に上げた)、trials.sh は題名の画面を絵を書く口の無い node/stage.mjs で動かし、ci.yml は絵を成果物に入れない。
//! - sake の側は 1 本ごとに実時間の上限で止める。台本の期限は仮想の時刻なので、命令が少なく描画の重い体験版は期限に届かず、
//!   ジョブごと時間切れになって全ての体験版の結果が消える。
//! - 記録は窓の中身から撮る。画面から写すと、重なった別の窓や画面の外の端が、題名の画面として残る。
//!
//! 台本と記録の中身の形は scripts/ci/trial_scenes.py の check と test_trial_scenes.py が確かめる。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

/// 体験版の一覧。
const LIST: &str = "docs/trials.tsv";
/// 台本と記録の置き場。
const SCENES: &str = "docs/trial-scenes/";
/// 台帳。
const STAGES: &str = "docs/trial-stages.tsv";
/// 記録を撮る台本。
const RECORDER: &str = "scripts/ci/trial_windows.py";
/// 窓の中身を写す行。
const CONTENTS: &str = "            done = user32.PrintWindow(hwnd, memory, 3)\n";
/// sake の側を動かす台本。
const SCRIPT: &str = "scripts/ci/trials.sh";
/// 成果物を上げるもの。
const UPLOADS: [&str; 2] = [".github/workflows/ci.yml", ".github/workflows/trial-windows.yml"];
/// 画面の絵の印。
const PICTURES: [&str; 5] = [".png", ".bmp", ".jpg", "b\"\\x89PNG", "b\"BM"];
/// sake の画面の絵を書かせる引数 (`sake prof run --shots`)。
const FILMS: &str = "--shots";

/// 体験版を実時間の上限の中で動かす所。
const BOUNDED: &str = "timeout \"$stage_seconds\" node \"$root/node/stage.mjs\" ";

/// 台帳と照らす CI の段。
const STEP: &str = "          TRIALS_STAGES: \"true\"\n        run: scripts/ci/trials.sh\n";

/// 表の一欄目 (注釈と空の行は除く)。
fn first_fields(text: &str) -> BTreeSet<&str> {
    text.lines().filter(|line| !line.starts_with('#') && !line.trim().is_empty()).filter_map(|line| line.split('\t').next()).collect()
}

/// 台本の最後の手が題名の画面に着く手か。
fn ends_at_title(plan: &str) -> bool {
    let last = plan.lines().map(|line| line.split('#').next().unwrap_or_default().trim()).rfind(|line| !line.is_empty()).unwrap_or_default();
    let mut words = last.split_whitespace();
    matches!((words.next(), words.next()), (Some("arrive" | "until"), Some("title")))
}

/// 題名の画面の判定が揃い、画面の絵を出さない。
fn trial_scenes(repo: &Repo, report: &mut Report) {
    let (trials, ledger) = (first_fields(repo.text(LIST)), first_fields(repo.text(STAGES)));
    for sha in &trials {
        let has = |name: &str| repo.has(&format!("{SCENES}{sha}/{name}"));
        let state = (has("excluded.txt"), has("plan.txt"), has("windows.txt"), ledger.contains(sha));
        if !matches!(state, (true, false, false, false) | (false, true, true, true)) {
            report.add(LIST, 1, format!("{sha}: 台本 plan.txt・Windows の記録 windows.txt・{STAGES} の行を全て持つか、判定しない理由 excluded.txt だけを持つ (今は 理由・台本・記録・行 = {state:?})"));
        }
    }
    for sha in ledger.difference(&trials) {
        report.add(STAGES, 1, format!("{sha} は {LIST} に無い"));
    }
    for (path, text) in repo.under(SCENES, "/plan.txt") {
        if !ends_at_title(text) {
            report.add(path, 1, "台本が題名の画面 title に着く手で終わっていない (本編へは進めない)");
        }
    }
    for path in std::iter::once(RECORDER).chain(UPLOADS) {
        for (line_no, line) in (1..).zip(repo.text(path).lines()) {
            if !line.trim_start().starts_with('#')
                && let Some(found) = PICTURES.iter().find(|mark| line.contains(**mark))
            {
                report.add(path, line_no, format!("体験版の画面の絵を書くか上げている ({found})。リポジトリと成果物は公開なので、升の色だけを出す"));
            }
        }
    }
    if !repo.text(RECORDER).contains(CONTENTS) {
        report.add(RECORDER, 1, "画面いっぱいでない窓の中身を PrintWindow で写していない (画面から写すと、重なった窓とはみ出した端が記録に入る)");
    }
    if !repo.text(UPLOADS[0]).contains(STEP) {
        report.add(UPLOADS[0], 1, "題名の画面を台帳と照らす段が無い (毎朝の全件検査で後退が見えない)");
    }
    if repo.text(SCRIPT).contains(FILMS) {
        report.add(SCRIPT, 1, format!("sake に画面の絵を書かせている ({FILMS})。題名の画面は node/stage.mjs で動かす"));
    }
    if !repo.text(SCRIPT).contains(BOUNDED) {
        report.add(SCRIPT, 1, format!("題名の画面までの実行に実時間の上限が無い ({BOUNDED})。1 本の遅い体験版がジョブを時間切れにする"));
    }
}

/// 自己試験: 題名の画面に着いた体験版の台帳の行を消す。
fn no_row(repo: &mut Repo) {
    repo.edit(STAGES, |text| text.replacen("2199ecb690a9\ttitle\n", "", 1));
}

/// 自己試験: 台帳に無い体験版の行を足す。
fn unknown_row(repo: &mut Repo) {
    repo.append(STAGES, "000000000000\tnone\n");
}

/// 自己試験: 記録を消す。
fn no_record(repo: &mut Repo) {
    repo.remove("docs/trial-scenes/2199ecb690a9/windows.txt");
}

/// 自己試験: 判定しない体験版に台本を置く。
fn plan_for_excluded(repo: &mut Repo) {
    repo.edit("docs/trial-scenes/46663181b48b/plan.txt", |_| "arrive title\n".to_owned());
}

/// 自己試験: 台本が題名の画面の先へ進む。
fn past_title(repo: &mut Repo) {
    repo.append("docs/trial-scenes/2199ecb690a9/plan.txt", "click 640 600\narrive story\n");
}

/// 自己試験: 記録する側が画面を PNG で書く (最初の版の誤り)。
fn films(repo: &mut Repo) {
    repo.append(RECORDER, "open(os.path.join(out, 'film', f'{at}.png'), 'wb')\n");
}

/// 自己試験: 窓を画面から写す (体験版 113f の記録の左上に、重なった黒い窓が入った)。
fn covered(repo: &mut Repo) {
    repo.edit(RECORDER, |text| text.replacen("user32.PrintWindow(hwnd, memory, 3)", "gdi32.BitBlt(memory, 0, 0, width, height, source, left, top, 0x00CC0020)", 1));
}

/// 自己試験: CI が画面の絵を成果物に入れる。
fn uploads(repo: &mut Repo) {
    repo.edit(".github/workflows/ci.yml", |text| text.replacen("            target/trials-out/*.log\n", "            target/trials-out/*.log\n            target/trials-out/stages/*/*.bmp\n", 1));
}

/// 自己試験: CI が台帳と照らさない。
fn not_checked(repo: &mut Repo) {
    repo.edit(".github/workflows/ci.yml", |text| text.replacen(STEP, "          TRIALS_STAGES: \"true\"\n        run: true\n", 1));
}

/// 自己試験: 題名の画面を、画面の絵を書く `sake prof run` で動かす。
fn keeps(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen("node \"$root/node/stage.mjs\"", "\"$sake\" prof run --shots \"$place\"", 1));
}

/// 自己試験: 実時間の上限を外す (体験版 9ecf の遅い描画で、ジョブが 30 分の上限を超えた)。
fn unbounded(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(BOUNDED, "node \"$root/node/stage.mjs\" ", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trial-scenes",
    kind: crate::Kind::Ledger,
    about: "docs/trials.tsv の体験版は、題名の画面で終わる台本と Windows の記録と docs/trial-stages.tsv の行を全て持つか、判定しない理由だけを持つ。画面の絵は書かず、公開の成果物に入れない",
    check: trial_scenes,
    breaks: &[no_row, unknown_row, no_record, plan_for_excluded, past_title, films, covered, uploads, not_checked, keeps, unbounded],
};
