//! CI のこの run の、変更の起点と、走らせるジョブ。

use std::process::Command;

use sake_ci::again::Again;
use sake_ci::flux;
use sake_ci::guests::{Compared, compared};
use sake_ci::jobs::{BUSY, CI, Selected, plan};
use sake_ci::pick::Choice;
use sake_ci::{length, proof, suite};
use sake_guestbuild::tool::{output, read, tell};

use crate::{git, run};

mod hourly;

/// 毎時の main の run を指す、知らせの名前の代わり (ci.yml の `SAKE_HOURLY`)。
const HOURLY: &str = "hourly";

/// 毎時の run で、この一時間に作って scope を通した main の run があれば、この run を取り消す。成功で終えると、次の run の変更の起点がここまで進み、
/// 確かめていないコミットが抜ける。
fn yield_to_recent() -> Result<(), String> {
    let own = from("GITHUB_RUN_ID");
    let id = own.parse().map_err(|error| format!("hourly: run id {own}: {error}"))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|error| error.to_string())?.as_secs();
    if !hourly::recent(id, now, utc, api)? {
        return Ok(());
    }
    println!("この一時間に作って scope を通した main の run があるので、この run を取り消す");
    let cancel = format!("repos/{}/actions/runs/{own}/cancel", from("GITHUB_REPOSITORY"));
    output(Command::new("gh").args(["api", "-X", "POST", &cancel]))?;
    // scope を失敗で終えると、取り消しが届く前でも、後のジョブは始まらない。
    Err("この run は取り消した".to_owned())
}

/// GitHub の created 検索に渡す UTC 秒。毎時の scope は Ubuntu で走る。
fn utc(epoch: u64) -> Result<String, String> {
    let bytes = output(Command::new("date").args(["-u", "-d", &format!("@{epoch}"), "+%Y-%m-%dT%H:%M:%SZ"]))?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
}

/// CI の環境変数。手元では空。
fn from(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// この run が、途中結果を残すか (main の run だけ。PR の残すものは他の PR から見えない)。
pub fn keeps() -> bool {
    from("GITHUB_REF") == "refs/heads/main"
}

/// GitHub の API の答えのうち、`query` の選ぶもの。
fn api(path: &str, query: &str) -> Result<String, String> {
    let bytes = output(Command::new("gh").args(["api", &format!("repos/{}/{path}", from("GITHUB_REPOSITORY")), "--jq", query]))?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
}

/// 全件の実行 (予定でも手の起動でも) を走らせるかを `GITHUB_OUTPUT` の `run` に書く。順番を待つ PR の CI の run が [`BUSY`] 本以上あれば飛ばす。
/// `workflow` の過去の run のうち、最後に全件を走らせたものと通ったものの日時を要約に出す (飛ばした run は report のジョブも飛ぶ)。
pub fn quiet(workflow: &str) -> Result<bool, String> {
    let waiting = api("actions/workflows/ci.yml/runs?event=pull_request&status=queued&per_page=1", ".total_count")?;
    let waiting: u64 = waiting.parse().map_err(|error| format!("待っている run の数 {waiting}: {error}"))?;
    let run = waiting < BUSY;
    let past = api(&format!("actions/workflows/{workflow}/runs?status=completed&per_page=30"), ".workflow_runs[] | \"\\(.id) \\(.created_at) \\(.conclusion)\"")?;
    let (mut ran, mut passed) = (None, None);
    for line in past.lines() {
        let mut words = line.split(' ');
        let (Some(id), Some(at), Some(result)) = (words.next(), words.next(), words.next()) else { return Err(format!("run の一覧を読めない: {line}")) };
        let full = api(&format!("actions/runs/{id}/jobs?per_page=100"), ".jobs[] | select(.name == \"report\" and (.conclusion == \"success\" or .conclusion == \"failure\")) | .id")?;
        if full.is_empty() {
            continue;
        }
        ran = ran.or_else(|| Some(format!("{at} ({result})")));
        if result == "success" {
            passed = Some(at.to_owned());
            break;
        }
    }
    let none = || "直近 30 回に無い".to_owned();
    let said = format!("順番を待つ PR の run {waiting} 本: {}。最後に全件を走らせた日時 {}、通った日時 {}", if run { "全件を走らせる" } else { "飛ばす" }, ran.unwrap_or_else(none), passed.unwrap_or_else(none));
    println!("::warning::{said}");
    tell("GITHUB_STEP_SUMMARY", &format!("{said}\n"))?;
    tell("GITHUB_OUTPUT", &format!("run={run}\n"))?;
    Ok(true)
}

/// 変更を数え始めるコミット (無ければ、全ての検査を走らせる) と、前の run で落ちて足すもの。
fn base(event: &str) -> Result<(Option<String>, Again), String> {
    let commit = |name: &str| output(Command::new("git").args(["rev-parse", "--verify", &format!("{name}^{{commit}}")])).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned());
    match event {
        // 試す合流のコミットの、main の側の親。イベントの base は、PR を開いたときの古い main のままのことがある。
        "pull_request" => commit("HEAD^2").and_then(|_| commit("HEAD^1")).map(|base| (Some(base), Again::default())),
        HOURLY => checked_up_to(),
        _ => Ok((None, Again::default())),
    }
}

/// 最後に終わった main の run が確かめたコミット。落ちたものを全て読めれば、その run のコミットと落ちたもの。読めなければ、最後に成功した
/// run のコミット (落ちた run と、その後に入ったコミットの分を合わせて確かめる)。
fn checked_up_to() -> Result<(Option<String>, Again), String> {
    let runs = "actions/workflows/ci.yml/runs?branch=main&per_page=50";
    let ours = |commit: &str| !commit.is_empty() && Command::new("git").args(["merge-base", "--is-ancestor", commit, "HEAD"]).status().is_ok_and(|status| status.success());
    let last = api(runs, "[.workflow_runs[] | select(.conclusion == \"success\" or .conclusion == \"failure\")][0] // empty | \"\\(.id) \\(.head_sha) \\(.conclusion)\"")?;
    if let [id, head, conclusion] = last.split(' ').collect::<Vec<_>>().as_slice() {
        let mut again = Again::default();
        if ours(head) && (*conclusion == "success" || read_failures(id, &mut again)?) {
            return Ok((Some((*head).to_owned()), again));
        }
    }
    let passed = api(&format!("{runs}&status=success"), ".workflow_runs[0].head_sha // empty")?;
    Ok((Some(passed).filter(|commit| ours(commit)), Again::default()))
}

/// run `id` の落ちたジョブの記録を `again` に足す。全てのジョブの落ちたものを読めたら真。
fn read_failures(id: &str, again: &mut Again) -> Result<bool, String> {
    let jobs = api(&format!("actions/runs/{id}/jobs?per_page=100"), ".jobs[] | select(.conclusion != \"success\" and .conclusion != \"skipped\") | \"\\(.id) \\(.conclusion) \\(.name)\"")?;
    let mut all = !jobs.is_empty();
    for job in jobs.lines() {
        let mut words = job.splitn(3, ' ');
        let (Some(job), Some(conclusion), Some(name)) = (words.next(), words.next(), words.next()) else { return Err(format!("ジョブの一覧を読めない: {job}")) };
        let log = output(Command::new("gh").args(["api", &format!("repos/{}/actions/jobs/{job}/logs", from("GITHUB_REPOSITORY"))]))?;
        // 時間切れや取り消しのジョブは、残りを走らせていない。
        all &= conclusion == "failure" && again.read(name, &String::from_utf8_lossy(&log));
    }
    Ok(all)
}

/// 重いジョブと、早いジョブ (リンター・clippy・試験) を走らせるか。
///
/// 下書きの PR ではどちらも走らせない: 手元で同じ検査ができ、途中の push が同時実行の枠 20 を塞ぐ。下書きの印は run を始めた知らせの中身でなく、今の PR に
/// 問う: push の直後に下書きを外すと、push の run が残ることがあり、知らせの中身で決めると、重いジョブが一度も走らないまま緑に見えた。main の毎時の run の
/// 重いジョブは、合流の前に PR の run が同じ変更で走らせたもの。
fn ready(event: &str) -> Result<(bool, bool), String> {
    let number = from("PR_NUMBER");
    if event == HOURLY {
        return Ok((false, true));
    }
    let ready = number.is_empty() || api(&format!("pulls/{number}"), ".draft")? == "false";
    Ok((ready, ready))
}

/// この run の答えを `GITHUB_OUTPUT` に書く。
pub fn write() -> Result<bool, String> {
    let event = if from("SAKE_HOURLY") == "true" { HOURLY.to_owned() } else { from("GITHUB_EVENT_NAME") };
    if event == HOURLY {
        yield_to_recent()?;
    }
    let (base, again) = base(&event)?;
    let (heavy, light) = ready(&event)?;
    let change = base.as_deref().map(git::change).transpose()?;
    // 前に通ってから何も入っていなければ、毎時の run は何も確かめない。
    let light = light && !(event == HOURLY && again.is_empty() && change.as_ref().is_some_and(|change| change.files.is_empty()));
    if let Some(change) = change.as_ref().filter(|_| event == "pull_request") {
        suite::tightened(change)?;
        length::within(change)?;
    }
    let repo = git::repo()?;
    if let Some(change) = change.as_ref().filter(|_| event == "pull_request") {
        suite::filler(change, &repo)?;
    }
    let every = proof::proofs(&repo).len();
    let selected = match &change {
        None => Selected { tests: Choice::All, proofs: every, c_proofs: proof::c_proofs(&repo)?.len(), flux: Choice::All, guests: Compared { native: Choice::All, hosted: Choice::All } },
        Some(change) => Selected {
            tests: match again.tests_added(suite::select(change, run::map()?.as_ref(), &repo)?) {
                Choice::All => Choice::All,
                Choice::Some(picked) => Choice::Some(picked.len()),
            },
            proofs: match proof::select(change, &repo) {
                Choice::All => every,
                Choice::Some(proofs) => proofs.len(),
            },
            c_proofs: proof::select_c(change, &repo)?.len(),
            flux: if again.flux { Choice::All } else { flux::select(change, &repo)? },
            guests: {
                let compared = compared(change, &repo)?;
                Compared { native: again.guests_added(compared.native), hosted: compared.hosted }
            },
        },
    };
    let mut text = format!("base={}\nready={heavy}\nchecked={light}\nagain={}\n", base.unwrap_or_default(), again.written());
    for (name, value) in plan(change.as_ref(), &selected, &read(std::path::Path::new(CI))?) {
        text.push_str(&format!("{name}={value}\n"));
    }
    println!("{text}証明 {} 件、試験 {:?}", selected.proofs, selected.tests);
    tell("GITHUB_OUTPUT", &text)?;
    Ok(true)
}

