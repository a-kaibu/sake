//! CI の待ち行列を詰まらせない (2026-12-19、PR が少ないのに Actions の待ちが 30〜40 分になった)。
//!
//! - PR の run は、新しい push と閉じた (マージした) PR が実行中のものを取り消す: `pull_request` は `closed` も受け、
//!   concurrency は PR のときだけ cancel-in-progress。closed の run は全てのジョブを動かさない (取り消すためだけの run)。
//!   PR の concurrency の組は PR の番号で分ける。マージで閉じた PR の run の `github.ref` は合流先の main になるので、
//!   ref の組だと main の push の run を取り消す (2026-12-20、main の run が全て取り消されていた)。push の組は ref の一つ:
//!   走っている run は最後まで走り、待っている古いコミットの run だけを新しい push が置き換える (こた 2026-12-22「飛ばす」。
//!   コミットごとの組では、続けてマージした数だけ 9 ジョブが枠を塞いだ)。
//! - 取り消された run でジョブを始めない: ジョブの条件に `always()` を書かない (`!cancelled()` を使う)。
//! - 変異試験は PR では走らせず、main に入った全ての差分に毎朝 (nightly.yml) が、変異の数から決めた shard で当てる
//!   (こた 2026-12-22、重い検査は一日一度。PR ごとの 8 個の shard が枠を塞いでいた)。
//! - Windows のジョブは、ツールチェーン・cargo のキャッシュ・一時ファイルを速い D: (RUNNER_TEMP) に置く。既定の
//!   C: はネットワーク越しの遅いディスク。
//! - 変異試験の増分ビルドは scripts/ci/mutants.py が子のプロセスに渡す。Swatinem/rust-cache が GITHUB_ENV に書く
//!   CARGO_INCREMENTAL=0 はジョブの env より勝つので、ワークフローの env で "1" を書いても効かない (変異ごとに sake を
//!   一から作り直し、一件 260 秒かかっていた)。
//! - Kani の証明は crate ごとに一度の `cargo kani` で解く (scripts/ci/kani.py)。証明ごとに `--harness` で呼ぶと、その
//!   たびに crate 全体をコンパイルし直す (2026-12-21、証明 190 本で 1 本 10 秒、二つのジョブで 23 分ずつかかっていた)。
//! - 下書きの PR では、手元で確かめられない Windows の照合 ([`DRAFT`]) だけを走らせ、他は飛ばす (2026-12-22、三十のスレッドの途中の push が
//!   枠 20 を塞ぎ、マージを待つ PR が待っていた。こた「ci詰まってるよ！」。重いジョブだけを飛ばしていた 2026-12-21 は、100 回の run のうち 52 回が次の
//!   push で取り消され、動いている PR の半分は下書きだった)。GitHub は下書きをマージできず、下書きを外すと
//!   `ready_for_review` の run が全てのジョブを走らせるので、全ての検査を通らずに main に入る道は無い。
//!   下書きかは scope が今の PR に問う (scripts/ci/ready.sh)。知らせの中身で決めると、push の直後に下書きを外したとき、push の run
//!   だけが残って重いジョブが一度も走らなかった (2026-12-22)。早いジョブ ([`EARLY`]) も同じ答えを待つ。
//! - main の push では早いジョブだけを走らせる (2026-12-22、続けてマージすると、PR が走らせたばかりの重いジョブを main がもう一度
//!   走らせ、枠 20 のうち 5 つを塞いで PR の run が 5〜10 分待っていた)。合わさった main は毎朝の run が全件で確かめる。
//! - 配布の実行ファイルがある道具はそれを使い ([`TOOLS`])、PR ごとにソースから作らない (cargo-mutants のキャッシュは
//!   PR の run が自分の ref にだけ残し、他の PR からは見えず、毎回 1 分作っていた)。
//! - Swatinem/rust-cache は、target/ の下を使う段 (他のリポジトリの取り出しなど) の前に置く。鍵の一部だけが合うキャッシュを戻すと target の知らない
//!   中身を消し、target の下に取り出した kikizake の .git も消えた (2026-12-21、Cargo.lock を変えた PR だけが落ちた)。
//!   取り出した Cargo.toml や rust-toolchain.toml は鍵にも入り、保存した側と鍵が合わなくなる。

use crate::{Repo, Report, Rule};

const CI: &str = ".github/workflows/ci.yml";
const WEEKLY: &str = ".github/workflows/weekly.yml";
const NIGHTLY: &str = ".github/workflows/nightly.yml";
const MUTANTS_PY: &str = "scripts/ci/mutants.py";
const KANI_PY: &str = "scripts/ci/kani.py";
/// CI が全ての証明を解く段と、その照合の自己試験の段。
const KANI_STEPS: [&str; 2] = ["        run: python3 -B scripts/ci/kani.py \"$CHECK_BASE\"\n", "        run: python3 -B scripts/ci/test_kani.py\n"];
/// 全ての PR が足す台帳が名前の順であることを確かめる段 (末尾に足すと PR どうしが必ず衝突し、CI をやり直す)。
const LEDGER_ORDER: &str = "        run: python3 -B scripts/ci/test_ledgers.py && python3 -B scripts/ci/ledgers.py check\n";
/// crate ごとに一度の `cargo kani` の呼び方。
const KANI_CALL: &str = "[\"cargo\", \"kani\", \"-p\", package,";
/// 選んだ証明を一度の呼び出しに並べる所。
const KANI_PICKED: &str = "picked = [] if every else [\"--exact\", *(part for name in names for part in (\"--harness\", name))]";
/// 台帳の照合。変異試験の道具のうち PR の CI が使うのはこれだけ。
const MUTANTS_CHECK: &str = "mutants.py check";

/// target とツールチェーンのキャッシュを戻す段。
const CACHE: &str = "uses: Swatinem/rust-cache@";
/// closed の run でジョブを動かさない条件。
const OPEN: &str = "github.event.action != 'closed'";
/// PR の受ける種類。
const TYPES: &str = "    types: [opened, synchronize, reopened, ready_for_review, closed]\n";
/// 下書きの PR でジョブを動かさない条件。
const READY: &str = "needs.scope.outputs.ready == 'true'";
/// 下書きの PR で早いジョブを動かさない条件 (main の push では動かす)。
const CHECKED: &str = "needs.scope.outputs.checked == 'true'";
/// scope が下書きかを今の PR に問う段と、その答え。
const ASKED: [&str; 3] = [
    "      ready: ${{ steps.ready.outputs.ready }}\n",
    "      checked: ${{ steps.ready.outputs.checked }}\n",
    "      - id: ready\n        env:\n          GH_TOKEN: ${{ github.token }}\n          PR_NUMBER: ${{ github.event.pull_request.number }}\n        run: scripts/ci/ready.sh\n",
];
/// 知らせの中身の下書きの印 (run が始まった後に外したことが分からない)。
const STALE: &str = "github.event.pull_request.draft";
const READY_SH: &str = "scripts/ci/ready.sh";
/// 今の下書きの印を問う呼び出し。
const NOW: &str = "gh api \"repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER\" --jq '.draft | not'";
/// 早いジョブは下書きの PR でだけ飛ばす。
const EARLY_SKIPPED: [&str; 2] = ["\nchecked=true\n", "\n    checked=\"$ready\"\n"];
/// main の push で重いジョブを飛ばす所。
const PUSHED: &str = "if [ \"$GITHUB_EVENT_NAME\" = push ]; then\n    ready=false\n";
/// PR では走らず、main の run だけが走らせるジョブの条件。
const MAIN_ONLY: &str = "&& github.ref == 'refs/heads/main'";
/// 下書きの PR でも走らせるジョブ。
const DRAFT: [&str; 2] = ["scope", "windows"];
/// main の push でも走らせる早いジョブ。
const EARLY: [&str; 3] = ["lint", "clippy", "test"];
/// 配布の実行ファイルを入れる台本と、その呼び方。
const TOOLS: [&str; 3] = ["scripts/ci/nextest.sh", "scripts/ci/cargo-mutants.sh", "scripts/ci/z3.sh"];
const PREBUILT: &str = "\ninstall_prebuilt ";
/// 書庫のパッケージを入れる唯一の台本と、応えの無い鏡を待ち続けないための取り寄せの時間の上限。
const APT: &str = "scripts/ci/apt.sh";
const APT_LIMITED: [&str; 3] = [
    "    sudo timeout -k 5 60 \"${apt[@]}\" update &&\n",
    "        sudo timeout -k 5 120 \"${apt[@]}\" install -y --no-install-recommends --download-only \"$@\"\n",
    "        sudo \"${apt[@]}\" install -y --no-install-recommends --no-download \"$@\"\n",
];
/// PR だけ実行中の run を取り消す。
const CANCEL: &str = "  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n";
/// PR の run は PR の番号の組 (閉じた PR の github.ref は main で、ref の組だと main の run を取り消す)。push の run は
/// ref の一つの組 (待っている古いコミットの run だけを新しい push が置き換える)。
const GROUP: &str = "  group: ${{ github.workflow }}-${{ github.event.pull_request.number && format('pr-{0}', github.event.pull_request.number) || github.ref }}\n";
/// 毎朝の差分の変異の shard を変異の数から決める。
const PLANNED: &str = "        shard: ${{ fromJSON(needs.plan.outputs.shards) }}\n";
/// Windows のジョブが D: に移す環境変数 (GITHUB_ENV に書く行)。
const D_DRIVE: [&str; 4] = ["echo \"CARGO_HOME=$root\\\\cargo\"", "echo \"RUSTUP_HOME=$root\\\\rustup\"", "echo \"TEMP=$root\\\\tmp\"", "echo \"TMP=$root\\\\tmp\""];
/// 変異試験の子のプロセスに渡す増分ビルド。
const INCREMENTAL: &str = "MUTANTS_ENV = {\"CARGO_INCREMENTAL\": \"1\", \"CARGO_PROFILE_TEST_DEBUG\": \"0\"";

/// `jobs:` の下のジョブ: (名前, 行番号, 中身の行)。
fn jobs(text: &str) -> Vec<(&str, usize, Vec<&str>)> {
    let mut found: Vec<(&str, usize, Vec<&str>)> = Vec::new();
    let mut inside = false;
    for (at, line) in text.lines().enumerate() {
        if line == "jobs:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(name) = line.strip_prefix("  ").and_then(|rest| rest.strip_suffix(':'))
            && !name.starts_with(' ')
            && !name.starts_with('#')
        {
            found.push((name, at.saturating_add(1), Vec::new()));
        } else if let Some((_, _, body)) = found.last_mut() {
            body.push(line);
        }
    }
    found
}

/// パッケージは時間を限って取り寄せる台本だけが入れる (直に呼んだ apt-get は、応えの無い鏡を待ってジョブを何十分も止める)。
fn apt_limited(repo: &Repo, report: &mut Report) {
    for line in APT_LIMITED {
        if !repo.text(APT).contains(line) {
            report.add(APT, 1, format!("`{}` が無い (取り寄せの時間を限り、組み込みは網を使わない)", line.trim()));
        }
    }
    for (path, text) in repo.under(".github/workflows/", ".yml").chain(repo.under("scripts/", ".sh")) {
        if path == APT {
            continue;
        }
        for (at, _) in text.lines().enumerate().filter(|(_, row)| row.contains("apt-get") || row.contains("apt install")) {
            report.add(path, at.saturating_add(1), format!("apt を直に呼ぶ ({APT} を使う。応えの無い鏡を待ち続け、枠を塞ぐ)"));
        }
    }
}

/// CI の待ち行列の約束。
pub fn ci_queue(repo: &Repo, report: &mut Report) {
    let ci = repo.text(CI).replace("\r\n", "\n");
    if !ci.contains(TYPES) {
        report.add(CI, 1, "pull_request が closed か ready_for_review を受けない (閉じた PR の run が最後まで走り続けるか、下書きを外したときに重いジョブが走らない)");
    }
    if !ci.contains(CANCEL) {
        report.add(CI, 1, "PR の concurrency が実行中の run を取り消さない (古い push の run が枠を塞ぐ)");
    }
    if !ci.contains(GROUP) {
        report.add(CI, 1, "concurrency の組が PR の番号と push の ref で分かれていない (マージで閉じた PR の run が main の push の run を取り消すか、続けてマージした数だけ main の run が枠を塞ぐ)");
    }
    let found = jobs(&ci);
    if found.is_empty() {
        report.add(CI, 1, "ジョブが無い");
    }
    for (name, line, body) in &found {
        let condition = body.iter().find_map(|row| row.strip_prefix("    if: "));
        match condition {
            Some(text) if text.contains(OPEN) => {}
            _ => report.add(CI, *line, format!("ジョブ {name} の条件が closed の run を除かない (`{OPEN}`)")),
        }
        if condition.is_some_and(|text| text.contains("always()")) {
            report.add(CI, *line, format!("ジョブ {name} が always() で取り消された run でも始まる (`!cancelled()` を使う)"));
        }
    }
    drafts(&found, report);
    if ASKED.iter().any(|part| !ci.contains(part)) || ci.contains(STALE) || !repo.text(READY_SH).contains(NOW) || EARLY_SKIPPED.iter().any(|line| !repo.text(READY_SH).contains(line)) {
        report.add(CI, 1, format!("下書きかを {READY_SH} で今の PR に問わない (知らせの中身では、push の直後に下書きを外した PR の重いジョブが一度も走らずに緑になる)"));
    }
    if !repo.text(READY_SH).contains(PUSHED) {
        report.add(READY_SH, 1, "main の push が、PR の走らせたばかりの重いジョブをもう一度走らせる (枠を塞ぎ、PR の run が待つ)");
    }
    if !ci.contains(LEDGER_ORDER) {
        report.add(CI, 1, format!("CI が `{}` を走らせていない (台帳の末尾に足す PR どうしが衝突する)", LEDGER_ORDER.trim()));
    }
    if let Some(at) = ci.lines().position(|row| row.contains("mutants.py ") && !row.contains(MUTANTS_CHECK)) {
        report.add(CI, at.saturating_add(1), "PR の CI が変異試験を走らせる (毎朝の nightly.yml が main に入った差分に当てる)");
    }
    kani_once(repo, &ci, report);
    apt_limited(repo, report);
    for tool in TOOLS {
        let script = repo.text(tool);
        if !script.contains(PREBUILT) || script.contains("cargo install") {
            report.add(tool, 1, "配布の実行ファイル (install_prebuilt) を使わず、ソースから作る");
        }
    }
    if !repo.text(NIGHTLY).contains(PLANNED) {
        report.add(NIGHTLY, 1, "毎朝の mutants diff の shard を plan が変異の数から決めていない");
    }
    for line in D_DRIVE {
        if !ci.contains(line) {
            report.add(CI, 1, format!("Windows のジョブが `{line}` で D: に置いていない (C: は遅いディスク)"));
        }
    }
    for workflow in [CI, WEEKLY, NIGHTLY] {
        cache_first(workflow, &jobs(repo.text(workflow)), report);
        for (at, row) in repo.text(workflow).lines().enumerate() {
            if row.trim() == "CARGO_INCREMENTAL: \"1\"" {
                report.add(workflow, at.saturating_add(1), "ワークフローの env の CARGO_INCREMENTAL=1 は rust-cache の GITHUB_ENV に負けて効かない (scripts/ci/mutants.py が渡す)");
            }
        }
    }
    if !repo.text(MUTANTS_PY).contains(INCREMENTAL) {
        report.add(MUTANTS_PY, 1, "変異試験の子のプロセスに CARGO_INCREMENTAL=1 と CARGO_PROFILE_TEST_DEBUG=0 を渡していない (変異ごとに一から作り直すか、デバッグの情報を全ての試験にリンクする)");
    }
}

/// 下書きの PR で走るのは Windows の照合だけ。早いジョブは、下書きの PR でだけ飛ばす。
fn drafts(found: &[(&str, usize, Vec<&str>)], report: &mut Report) {
    for (name, line, body) in found {
        let condition = body.iter().find_map(|row| row.strip_prefix("    if: ")).unwrap_or_default();
        let skipped = condition.contains(READY) || condition.contains(MAIN_ONLY);
        if EARLY.contains(name) {
            if !condition.contains(CHECKED) || skipped {
                report.add(CI, *line, format!("早いジョブ {name} が、下書きの PR でだけ飛ばす形でない (`{CHECKED}`)"));
            }
            continue;
        }
        match (DRAFT.contains(name), skipped || condition.contains(CHECKED)) {
            (false, false) => report.add(CI, *line, format!("重いジョブ {name} が下書きの PR でも走る (`{READY}`)")),
            (true, true) => report.add(CI, *line, format!("ジョブ {name} が下書きの PR で走らない (手元で確かめられない)")),
            (false, true) | (true, false) => {}
        }
    }
}

/// rust-cache で target を戻す前に、target/ の下を使うジョブが無い。鍵が部分一致のとき、rust-cache は戻した後に target/ の
/// 知らない中身を消す (kikizake の checkout の .git が消え、固定した revision のファイルを読めなくなった)。
fn cache_first(path: &str, found: &[(&str, usize, Vec<&str>)], report: &mut Report) {
    for (name, line, body) in found {
        let Some(cache) = body.iter().position(|row| row.contains(CACHE)) else { continue };
        if body.iter().take(cache).any(|row| !row.trim_start().starts_with('#') && row.contains(" target/")) {
            report.add(path, *line, format!("ジョブ {name} が rust-cache より前に target/ の下を使う (鍵が部分一致のとき消される。rust-cache を先に置く)"));
        }
    }
}

/// Kani の証明を crate ごとに一度のコンパイルで解く約束。
fn kani_once(repo: &Repo, ci: &str, report: &mut Report) {
    for step in KANI_STEPS {
        if !ci.contains(step) {
            report.add(CI, 1, format!("CI が `{}` を走らせていない", step.trim()));
        }
    }
    if ci.contains("--harness") {
        report.add(CI, 1, "CI が証明を選んで cargo kani を呼ぶ (呼ぶたびに crate 全体をコンパイルし直す。scripts/ci/kani.py が一度で解く)");
    }
    let driver = repo.text(KANI_PY);
    if driver.matches("\"cargo\", \"kani\"").count() != 1 || !driver.contains(KANI_CALL) || driver.matches("\"--harness\"").count() != 1 || !driver.contains(KANI_PICKED) {
        report.add(KANI_PY, 1, "cargo kani を crate ごとに一度だけ、選んだ証明を並べて呼んでいない (証明ごとに呼ぶと、そのたびに crate 全体をコンパイルし直す)");
    }
    for (path, text) in repo.under("crates/", ".rs").filter(|(path, _)| path.ends_with("/proofs.rs") || path.contains("/proofs/")) {
        for (at, line) in text.lines().enumerate() {
            if line.contains("map(|_|") && line.contains(".collect()") {
                report.add(path, at.saturating_add(1), "証明の任意の値を Vec に集めている (長さが定数として伝わらず、繰り返しが展開の上限まで広がる。配列に選んで切れ端を渡す)");
            }
        }
    }
}

/// 自己試験: 証明の任意の値を Vec に集める。
fn kani_collected(repo: &mut Repo) {
    repo.append("crates/sake/src/win/shlwapi/path/proofs.rs", "fn any_text(len: usize) -> Vec<u16> { (0..len).map(|_| kani::any()).collect() }");
}

/// 自己試験: rust-cache より前に kikizake を target/ の下へ置く。
fn checkout_before_cache(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen("      # 鍵が部分一致のとき、", "      - run: git clone kikizake target/kikizake-src\n      # 鍵が部分一致のとき、", 1));
}

/// 自己試験: 台帳の並びを確かめない。
fn ledgers_unordered(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(LEDGER_ORDER, "        run: true\n"));
}

/// 自己試験: closed を受けない。
fn no_closed(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(TYPES, ""));
}

/// 自己試験: 下書きを外したときの run を受けない。
fn no_ready(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace("ready_for_review, closed]", "closed]"));
}

/// 自己試験: 重いジョブの一つが下書きの PR でも走る。
fn heavy_on_draft(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(&format!(" && {READY}"), "", 1));
}

/// 自己試験: 下書きかを知らせの中身で決める。
fn stale_draft(repo: &mut Repo) {
    repo.edit(READY_SH, |text| text.replace(NOW, "echo \"$PR_READY\""));
}

/// 自己試験: main の push も重いジョブを走らせる。
fn heavy_on_push(repo: &mut Repo) {
    repo.edit(READY_SH, |text| text.replace(PUSHED, "if false; then\n    ready=false\n"));
}

/// 自己試験: scope が下書きかを答えない。
fn unasked_draft(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(ASKED[0], ""));
}

/// 自己試験: 重いジョブの一つが知らせの中身の下書きの印も見る。
fn event_draft(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(READY, &format!("{READY} && !{STALE}"), 1));
}

/// 自己試験: 早いジョブが下書きの PR でも走る。
fn early_on_draft(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(&format!(" && {CHECKED}"), "", 1));
}

/// 自己試験: 早いジョブが main の push で走らない (PR の引き継ぐ途中結果が古くなる)。
fn early_not_on_push(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(CHECKED, READY, 1));
}

/// 自己試験: scope が、下書きの PR でも早いジョブを走らせると答える。
fn early_always(repo: &mut Repo) {
    repo.edit(READY_SH, |text| text.replace(EARLY_SKIPPED[1], "\n"));
}

/// 自己試験: Windows の照合が下書きの PR で走らない。
fn windows_skipped(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(&format!("    if: {OPEN} && needs.scope.outputs.windows"), &format!("    if: {OPEN} && {READY} && needs.scope.outputs.windows"), 1));
}

/// 自己試験: 変異試験の道具をソースから作る。
fn tool_from_source(repo: &mut Repo) {
    repo.edit(TOOLS[1], |text| text.replace(PREBUILT, "\ncargo install --locked "));
}

/// 自己試験: apt を時間を限らずに直に呼ぶ。
fn apt_direct(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace("run: scripts/ci/apt.sh valgrind valgrind", "run: sudo apt-get install -y valgrind"));
}

/// 自己試験: 取り寄せの時間を限らない。
fn apt_unlimited(repo: &mut Repo) {
    repo.edit(APT, |text| text.replace("sudo timeout -k 5 60 ", "sudo "));
}

/// 自己試験: PR でも実行中の run を取り消さない。
fn no_cancel(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(CANCEL, "  cancel-in-progress: false\n"));
}

/// 自己試験: concurrency の組を ref だけで作る。
fn ref_group(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(GROUP, "  group: ${{ github.workflow }}-${{ github.ref }}\n"));
}

/// 自己試験: push の組をコミットごとに分ける (続けてマージした数だけ main の run が枠を塞ぐ)。
fn main_per_commit(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(" || github.ref }}", " || github.sha }}"));
}

/// 自己試験: 一つのジョブの条件から closed を除く条件を外す。
fn open_job(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(&format!("    if: {OPEN}\n"), "", 1));
}

/// 自己試験: 取り消された run でも始まる集約のジョブ。
fn always_job(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(&format!("    if: {OPEN}\n"), &format!("    if: always() && {OPEN}\n"), 1));
}

/// 自己試験: 毎朝の差分の変異を固定の 8 個の shard に戻す。
fn fixed_shards(repo: &mut Repo) {
    repo.edit(NIGHTLY, |text| text.replace(PLANNED, "        shard: [0, 1, 2, 3, 4, 5, 6, 7]\n"));
}

/// 自己試験: PR の CI に変異試験を戻す。
fn sharded_pr(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace("run: python3 -B scripts/ci/mutants.py check", "run: python3 scripts/ci/mutants.py diff \"$BASE\" ${{ matrix.shard }} 8"));
}

/// 自己試験: 効かないジョブの env で増分ビルドを指定し、スクリプトからは外す。
fn env_incremental(repo: &mut Repo) {
    repo.edit(WEEKLY, |text| text.replacen("    runs-on: ubuntu-24.04\n", "    runs-on: ubuntu-24.04\n    env:\n      CARGO_INCREMENTAL: \"1\"\n", 1));
}

/// 自己試験: Windows の一時ファイルを C: のままにする。
fn temp_on_c(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(D_DRIVE[2], "true"));
}

/// 自己試験: 変異試験の子のプロセスに増分ビルドを渡さない。
fn script_incremental(repo: &mut Repo) {
    repo.edit(MUTANTS_PY, |text| text.replace(INCREMENTAL, "MUTANTS_ENV = {\"CARGO_INCREMENTAL\": \"0\""));
}

/// 自己試験: 変異試験の試験にデバッグの情報を載せる。
fn mutants_debug(repo: &mut Repo) {
    repo.edit(MUTANTS_PY, |text| text.replace("\"CARGO_PROFILE_TEST_DEBUG\": \"0\", ", ""));
}

/// 自己試験: 証明ごとに cargo kani を呼ぶ (毎回コンパイルし直す)。
fn kani_per_proof(repo: &mut Repo) {
    repo.edit(KANI_PY, |text| text.replace(KANI_PICKED, "picked = [\"--harness\", names]"));
}

/// 自己試験: 証明を解く段が CI から消える。
fn kani_unrun(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(KANI_STEPS[0], "        run: true\n"));
}

/// 自己試験: 証明の照合の自己試験が CI から消える。
fn kani_unchecked(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(KANI_STEPS[1], "        run: true\n"));
}

/// 自己試験: CI が証明を選んで直に呼ぶ。
fn kani_picked(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(KANI_STEPS[0], &format!("{}      - run: cargo kani -p sake --harness user_rect_geometry\n", KANI_STEPS[0])));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ci-queue",
    kind: crate::Kind::Structure,
    about: "CI の待ち行列を詰まらせない: PR の新しい push と閉じた PR は実行中の run を取り消し (組は PR の番号で分け、main の push は実行中を止めず、待っている古い run だけを置き換える)、closed の run と取り消された run ではジョブを始めず、下書きの PR では早い検査だけを走らせて下書きを外したときに全てを走らせ、main の push でも早い検査だけを走らせ、配布の実行ファイルがある道具はソースから作らず、書庫のパッケージは時間を限って取り寄せ (scripts/ci/apt.sh)、変異試験は PR では走らせず毎朝が変異の数から決めた shard で当て、変異試験の増分ビルドは rust-cache に上書きされない形で渡し、Windows のジョブはツールチェーン・cargo のキャッシュ・一時ファイルを D: に置き、Kani の証明は crate ごとに一度のコンパイルで全て解き (任意の値は Vec に集めず配列に選ぶ)、rust-cache は target/ の下を使う前に戻し、PR がこぞって足す台帳は名前の順に並べる",
    check: ci_queue,
    breaks: &[ledgers_unordered, checkout_before_cache, no_closed, no_ready, heavy_on_draft, stale_draft, heavy_on_push, unasked_draft, event_draft, early_on_draft, early_not_on_push, early_always, windows_skipped, tool_from_source, apt_direct, apt_unlimited, no_cancel, ref_group, main_per_commit, open_job, always_job, fixed_shards, sharded_pr, env_incremental, script_incremental, mutants_debug, temp_on_c, kani_per_proof, kani_unrun, kani_unchecked, kani_picked, kani_collected],
};
