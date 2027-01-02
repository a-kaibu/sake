//! CI のこの run の、変更の起点と、走らせるジョブ。

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use sake_ci::again::Again;
use sake_ci::flux;
use sake_ci::guests::{Compared, compared};
use sake_ci::jobs::{BUSY, CI, Selected, plan};
use sake_ci::pick::Choice;
use sake_ci::reach::Reach;
use sake_ci::recorded::SUITES;
use sake_ci::{hourly, length, proof, reds, suite, touched};
use sake_guestbuild::tool::{output, read, tell};

use crate::{git, run};

/// 毎時の main の run を指す、知らせの名前の代わり (ci.yml の `SAKE_HOURLY`)。
const HOURLY: &str = "hourly";

/// この一時間に始めた main の run の番号を問う jq の式。`own` はこの run の番号。
fn recent(own: &str) -> String {
    format!(".workflow_runs[] | select(.id != {own} and (.event == \"push\" or .event == \"schedule\") and .conclusion != \"cancelled\" and (.created_at | fromdate) > now - 3600) | .id")
}

/// 毎時の run で、この一時間に始めて走り出した main の run があれば、この run を取り消す。成功で終えると、次の run の変更の起点がここまで進み、
/// 確かめていないコミットが抜ける。
fn yield_to_recent() -> Result<(), String> {
    let own = from("GITHUB_RUN_ID");
    for id in api("actions/workflows/ci.yml/runs?branch=main&per_page=50", &recent(&own))?.lines() {
        if !hourly::started(&api(&format!("actions/runs/{id}/jobs?filter=all&per_page=100"), hourly::JOBS)?) {
            continue;
        }
        println!("この一時間に始めた main の run {id} があるので、この run を取り消す");
        let cancel = format!("repos/{}/actions/runs/{own}/cancel", from("GITHUB_REPOSITORY"));
        output(Command::new("gh").args(["api", "-X", "POST", &cancel]))?;
        // scope を失敗で終えると、取り消しが届く前でも、後のジョブは始まらない。
        return Err("この run は取り消した".to_owned());
    }
    Ok(())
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

/// 変更を数え始めるコミット (無ければ、全ての検査を走らせる)、性能のゲートが比べるコミット、前の run で落ちて足すもの。
fn base(event: &str) -> Result<(Option<String>, Option<String>, Again), String> {
    let commit = |name: &str| output(Command::new("git").args(["rev-parse", "--verify", &format!("{name}^{{commit}}")])).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned());
    match event {
        // 試す合流のコミットの、main の側の親。イベントの base は、PR を開いたときの古い main のままのことがある。
        "pull_request" => commit("HEAD^2").and_then(|_| commit("HEAD^1")).map(|base| (Some(base.clone()), Some(base), Again::default())),
        HOURLY => checked_up_to(),
        _ => Ok((None, None, Again::default())),
    }
}

mod history;
mod reuse;

/// 毎時の起点は、取り消した run の数ではなく、実際に確かめた run から選ぶ。
fn checked_up_to() -> Result<(Option<String>, Option<String>, Again), String> {
    let own = from("GITHUB_RUN_ID").parse().map_err(|error| format!("hourly base: run id: {error}"))?;
    let ours = |commit: &str| Command::new("git").args(["merge-base", "--is-ancestor", commit, "HEAD"]).status().is_ok_and(|status| status.success());
    history::checked(own, ours, api, read_log)
}

/// 色付きの生ログは端末へ書かず、ここでだけ捕らえる。
fn read_log(id: u64) -> Result<Option<String>, String> {
    let repo = from("GITHUB_REPOSITORY");
    history::read_log_with(|allow| {
        let done = Command::new("gh").args(history::log_args(&repo, id, allow)).output()
            .map_err(|error| history::LogError::Failed(format!("gh を起こせない: {error}")))?;
        history::log_result(allow, done.status.success(), done.status, done.stdout, &done.stderr)
    })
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

/// 下書きでない PR の run で、変更が前の緑の run と同じなら、その run ([`reuse`])。
fn reused(event: &str, ready: bool, base: Option<&str>) -> Result<Option<u64>, String> {
    let (Some(base), "pull_request", true) = (base, event, ready) else { return Ok(None) };
    let head = output(Command::new("git").args(["rev-parse", "--verify", "HEAD^2^{commit}"]))?;
    reuse::green(&from("GITHUB_HEAD_REF"), base, String::from_utf8_lossy(&head).trim(), &mut api)
}

/// 性能のゲートのジョブの要否だけを、性能の起点から数えた `older` に置き換える。
fn hold_bench(planned: &mut BTreeMap<&'static str, String>, older: &BTreeMap<&'static str, String>) {
    for name in ["bench", "bench-parts"] {
        if let Some(value) = older.get(name) {
            planned.insert(name, value.clone());
        }
    }
}

/// 完走した main の run `id` の赤。
fn red(id: u64) -> Result<BTreeSet<String>, String> {
    let failed = api(&format!("actions/runs/{id}/jobs?per_page=100"), r#".jobs[] | select(.conclusion == "failure" or .conclusion == "timed_out") | "\(.id)\t\(.name)""#)?;
    let mut found = BTreeSet::new();
    for line in failed.lines() {
        let (job, name) = line.split_once('\t').ok_or_else(|| format!("ジョブの一覧を読めない: {line}"))?;
        let job = job.parse().map_err(|error| format!("ジョブの番号 {job}: {error}"))?;
        found.extend(reds::items(name, &read_log(job)?.unwrap_or_default()));
    }
    Ok(found)
}

/// main の最新の完走した run で増えた赤を、ラベル `main-full` の Issue にする。赤が無くなれば閉じる。何度走らせても、一つの run は一度だけ言う。
pub fn said_reds() -> Result<bool, String> {
    let mut done = String::new();
    for query in reds::FINISHED {
        done += &api(query, r#".workflow_runs[] | "\(.id)\t\(.head_sha)""#)?;
        done.push('\n');
    }
    let Some([(now, sha), (before, from_sha)]) = reds::newest_two(&done) else { return Ok(true) };
    let open = api("issues?labels=main-full&state=open&per_page=1", ".[0].number // empty")?;
    let repo = format!("{}/{}", from("GITHUB_SERVER_URL"), from("GITHUB_REPOSITORY"));
    let (at, issues) = (format!("{repo}/actions/runs/{now}"), format!("repos/{}/issues", from("GITHUB_REPOSITORY")));
    let post = |args: &[&str]| output(Command::new("gh").arg("api").args(args)).map(|_| ());
    let red_now = red(now)?;
    if red_now.is_empty() {
        if !open.is_empty() {
            post(&[&format!("{issues}/{open}"), "-X", "PATCH", "-f", "state=closed"])?;
        }
        return Ok(true);
    }
    let titles = api(&format!("compare/{from_sha}...{sha}"), r#".commits[].commit.message | split("\n")[0]"#)?;
    let Some(body) = reds::said(&red(before)?, &red_now, &at, &format!("{repo}/compare/{from_sha}...{sha}"), &titles) else { return Ok(true) };
    let body = format!("body={body}");
    if open.is_empty() {
        post(&[&issues, "-f", "title=main の全件の検査で赤が増えた", "-f", &body, "-f", "labels[]=main-full"])?;
    } else {
        let told = api(&format!("issues/{open}"), ".body")? + &api(&format!("issues/{open}/comments?per_page=100"), ".[].body")?;
        if !told.contains(&at) {
            post(&[&format!("{issues}/{open}/comments"), "-f", &body])?;
        }
    }
    Ok(true)
}

/// この run の答えを `GITHUB_OUTPUT` に書く。
pub fn write() -> Result<bool, String> {
    let event = if from("SAKE_HOURLY") == "true" { HOURLY.to_owned() } else { from("GITHUB_EVENT_NAME") };
    if event == HOURLY {
        yield_to_recent()?;
    }
    let (base, bench_base, again) = base(&event)?;
    let (mut heavy, mut light) = ready(&event)?;
    let reused = reused(&event, heavy, base.as_deref())?;
    if let Some(run) = reused {
        println!("::notice::変更は run {run} で全てを通したものと同じなので、何も走らせない");
        (heavy, light) = (false, false);
    }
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
    let tests = match &change {
        None => Choice::All,
        Some(change) => again.tests_added(suite::select(change, run::map()?.as_ref(), &repo, Reach::of(&event))?),
    };
    let node = run::node::needed(&tests);
    let selected = match &change {
        None => Selected { reach: Reach::of(&event), tests: Choice::All, proofs: every, c_proofs: proof::c_proofs(&repo)?.len(), flux: Choice::All, guests: Compared { native: Choice::All, hosted: Choice::All }, kikizake: BTreeSet::new() },
        Some(change) => Selected {
            reach: Reach::of(&event),
            tests: match tests {
                Choice::All => Choice::All,
                Choice::Some(picked) => Choice::Some(picked.len()),
            },
            proofs: match proof::select(change, &repo, &git::sources(change, &repo)?) {
                Choice::All => every,
                Choice::Some(proofs) => proofs.len(),
            },
            c_proofs: proof::select_c(change, &repo)?.len(),
            flux: if again.flux { Choice::All } else { flux::select(change, &repo, &git::users(change, &repo)?)? },
            guests: {
                let compared = compared(change, &repo)?;
                Compared { native: again.guests_added(compared.native), hosted: compared.hosted }
            },
            // 照合は PR の 5 分に収まらない (release のビルドだけで 3 分) ので、毎時の run が走らせる。落ちた後は全て。
            kikizake: match event.as_str() {
                HOURLY if again.kikizake => SUITES.iter().map(|suite| suite.name).collect(),
                HOURLY => touched::suites(change.paths()),
                _ => BTreeSet::new(),
            },
        },
    };
    let ci = read(std::path::Path::new(CI))?;
    let mut planned = plan(change.as_ref(), &selected, &ci);
    // 性能のゲートの起点が古ければ、走らせるかもその起点からの変更で決める。飛ばした run は成功になり、性能の起点が退行を越えて進む。
    if bench_base != base {
        let older = bench_base.as_deref().map(git::change).transpose()?;
        hold_bench(&mut planned, &plan(older.as_ref(), &selected, &ci));
    }
    Reach::of(&event).leave(&mut planned);
    let mut text = format!("base={}\nbench-base={}\nready={heavy}\nchecked={light}\ntest-node={node}\nagain={}\n", base.unwrap_or_default(), bench_base.unwrap_or_default(), again.written());
    let windows = sake_ci::guests::windows::matrix(&selected.guests.native, &repo, event == "pull_request")?;
    text.push_str(&format!("windows-groups={windows}\n"));
    if reused.is_some() {
        // 下書きでも走る唯一のジョブ。ほかは ready か checked を見る。
        planned.insert("windows", "false".to_owned());
    }
    for (name, value) in planned {
        text.push_str(&format!("{name}={value}\n"));
    }
    println!("{text}証明 {} 件、試験 {:?}", selected.proofs, selected.tests);
    tell("GITHUB_OUTPUT", &text)?;
    Ok(true)
}
