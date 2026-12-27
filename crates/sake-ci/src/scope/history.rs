//! 取り消し済みの run に埋もれない、毎時の変更の起点。

use std::collections::BTreeMap;
use std::process::Command;

use sake_ci::again::Again;

const PAGE: usize = 100;
const PAGES: usize = 2;
const ATTEMPTS: u64 = 4;
const REQUESTS: usize = 12;
const LOGS: usize = 8;
const RUNS: &str = "actions/workflows/ci.yml/runs?branch=main";
const RUN_QUERY: &str = r"([.total_count, (.workflow_runs | length)] | @tsv), (.workflow_runs[] | [.id, .head_sha, .head_branch, .event, .status, .conclusion, (.created_at | fromdate), .run_attempt] | @tsv)";
const JOB_QUERY: &str = r"([.total_count, (.jobs | length)] | @tsv), (.jobs[] | [.id, .status, .conclusion, .name] | @tsv)";

/// ログは端末へ書かず捕らえて解析する。CI の色付きログを gh の端末向けの制限で拒まない。
fn log_command(repo: &str, id: u64, allow: bool) -> Command {
    let mut command = Command::new("gh");
    command.arg("api");
    if allow {
        command.arg("--allow-escape-sequences");
    }
    command.arg(format!("repos/{repo}/actions/jobs/{id}/logs"));
    command
}

enum LogError {
    UnsupportedFlag,
    Failed(String),
}

fn unsupported_flag(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().next() == Some("unknown flag: --allow-escape-sequences")
}

fn log_bytes(repo: &str, id: u64, allow: bool) -> Result<Vec<u8>, LogError> {
    let done = log_command(repo, id, allow).output().map_err(|error| LogError::Failed(format!("gh を起こせない: {error}")))?;
    if done.status.success() {
        Ok(done.stdout)
    } else if allow && unsupported_flag(&done.stderr) {
        Err(LogError::UnsupportedFlag)
    } else {
        // 応答の生バイトを標準出力や標準エラーに書かない。
        Err(LogError::Failed(format!("gh が失敗した ({})", done.status)))
    }
}

fn read_log_with(mut read: impl FnMut(bool) -> Result<Vec<u8>, LogError>) -> Result<String, String> {
    let done = match read(true) {
        Err(LogError::UnsupportedFlag) => read(false),
        other => other,
    };
    done.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|error| match error {
        LogError::UnsupportedFlag => "gh のログを取る旗が使えない".to_owned(),
        LogError::Failed(error) => error,
    })
}

/// 古い gh は旗そのものを知らない場合だけ、元の呼び出しを一度試す。
pub(super) fn read_log(repo: &str, id: u64) -> Result<String, String> {
    read_log_with(|allow| log_bytes(repo, id, allow))
}

type Api<'a> = dyn FnMut(&str, &str) -> Result<String, String> + 'a;

fn fields<const N: usize>(line: &str) -> Result<[&str; N], String> {
    line.split('\t').collect::<Vec<_>>().try_into().map_err(|_| format!("hourly history: invalid row {line:?}"))
}

fn number(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("hourly history: invalid number {text:?}"))
}

fn rows(body: &str, offset: usize) -> Result<(usize, Vec<&str>), String> {
    let mut lines = body.lines();
    let [total, count] = fields(lines.next().ok_or("hourly history: missing page header")?)?;
    let total = usize::try_from(number(total)?).map_err(|_| "hourly history: total overflow")?;
    let count = usize::try_from(number(count)?).map_err(|_| "hourly history: count overflow")?;
    let rows = lines.collect::<Vec<_>>();
    if rows.len() != count || count != total.saturating_sub(offset).min(PAGE) {
        return Err("hourly history: incomplete page".to_owned());
    }
    Ok((total, rows))
}

#[derive(Debug)]
struct Run {
    id: u64,
    sha: String,
    created: u64,
    attempt: u64,
}

impl Run {
    const fn order(&self) -> (u64, u64) {
        (self.created, self.id)
    }
}

/// GitHub 側で結論を絞る。時刻が同じページ境界でも、同じ秒の候補を読み切ってから選ぶ。
fn latest(result: &str, own: u64, ours: &impl Fn(&str) -> bool, api: &mut Api<'_>) -> Result<Option<Run>, String> {
    let mut total_before = None;
    let mut last_created = u64::MAX;
    let mut best: Option<Run> = None;
    for page in 1..=PAGES {
        let body = api(&format!("{RUNS}&status={result}&per_page={PAGE}&page={page}"), RUN_QUERY)?;
        let (total, rows) = rows(&body, page.saturating_sub(1).saturating_mul(PAGE))?;
        if total_before.replace(total).is_some_and(|before| before != total) {
            return Err("hourly history: runs changed during pagination".to_owned());
        }
        for line in rows {
            let [id, sha, branch, event, status, conclusion, created, attempt] = fields(line)?;
            let (id, created, attempt) = (number(id)?, number(created)?, number(attempt)?);
            if created > last_created {
                return Err("hourly history: unexpected run order".to_owned());
            }
            last_created = created;
            if best.as_ref().is_some_and(|run| run.created > created) {
                return Ok(best);
            }
            if id == own || branch != "main" || !matches!(event, "push" | "schedule" | "workflow_dispatch")
                || status != "completed" || conclusion != result {
                continue;
            }
            if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) || id == 0 || attempt == 0 {
                return Err("hourly history: invalid run identity".to_owned());
            }
            if ours(sha) && best.as_ref().is_none_or(|run| run.order() < (created,id)) {
                best = Some(Run { id, sha:sha.to_owned(), created, attempt });
            }
        }
        if page.saturating_mul(PAGE) >= total {
            return Ok(best);
        }
    }
    Err("hourly history: filtered run history exceeds page budget".to_owned())
}

#[derive(Debug)]
struct Job {
    id: u64,
    conclusion: String,
}

/// 部分再実行では、前の試行にだけある scope や未再実行の失敗も残す。名前が重複する試行は推測しない。
fn jobs(run: &Run, failure: bool, api: &mut Api<'_>) -> Result<Option<BTreeMap<String,Job>>, String> {
    let all = failure && run.attempt > 1;
    if all && run.attempt > ATTEMPTS {
        return Ok(None);
    }
    let mut effective: BTreeMap<String,Job> = BTreeMap::new();
    for attempt in (1..=if all { run.attempt } else { 1 }).rev() {
        let path = if all { format!("actions/runs/{}/attempts/{attempt}/jobs?per_page={PAGE}&page=1", run.id) }
            else { format!("actions/runs/{}/jobs?filter=latest&per_page={PAGE}&page=1", run.id) };
        let body = api(&path, JOB_QUERY)?;
        let (total, rows) = rows(&body, 0)?;
        if total == 0 || total > PAGE {
            return Ok(None);
        }
        let mut names = BTreeMap::new();
        for line in rows {
            let [id,status,conclusion,name] = fields(line)?;
            let id = number(id)?;
            if status != "completed" || name.is_empty() || id == 0 || conclusion.is_empty() {
                return Ok(None);
            }
            if names.insert(name.to_owned(),Job { id, conclusion:conclusion.to_owned() }).is_some() {
                return Ok(None);
            }
        }
        for (name, job) in names {
            if let Some(newer) = effective.get(&name) {
                // 再実行で飛ばしただけの失敗は、確かめ直したことにしない。
                if newer.conclusion == "skipped" && !matches!(job.conclusion.as_str(), "success" | "skipped") {
                    return Ok(None);
                }
            } else {
                effective.insert(name, job);
            }
        }
    }
    Ok(effective.get("scope").is_some_and(|job| job.conclusion == "success").then_some(effective))
}

fn recovered(run: &Run, failure: bool, api: &mut Api<'_>, log: &mut impl FnMut(u64) -> Result<String,String>) -> Result<Option<Again>, String> {
    let Some(jobs) = jobs(run, failure, api)? else { return Ok(None) };
    let mut again = Again::default();
    let mut failed = 0_usize;
    for (name, job) in jobs {
        if matches!(job.conclusion.as_str(),"success" | "skipped") {
            continue;
        }
        if !failure || job.conclusion != "failure" || !(name == "flux" || name == "windows" || name == "test" || name.starts_with("test (")) {
            return Ok(None);
        }
        failed = failed.saturating_add(1);
        if failed > LOGS { return Ok(None) }
        let log = log(job.id)?;
        // 結果の途中までの記録から先へ進めない。通常の runner の終了行を確かめる。
        let ended = log.lines().any(|line| line.trim_end().ends_with("Cleaning up orphan processes"));
        if !ended || !again.read(&name, &log) {
            return Ok(None);
        }
    }
    // ログの名前を後のジョブへ渡すので、制御文字の残る記録からは先へ進めない。
    Ok(((failed != 0) == failure && !again.written().chars().any(char::is_control)).then_some(again))
}

/// 最新の失敗を復元できなければ最後の成功へ戻る。成功も確認できなければ起点を置かず全件を確認する。
pub(super) fn checked(own: u64, ours: impl Fn(&str) -> bool, mut api: impl FnMut(&str,&str) -> Result<String,String>, mut log: impl FnMut(u64) -> Result<String,String>) -> Result<(Option<String>,Again),String> {
    let mut requests=0_usize;
    let mut bounded = |path: &str, query: &str| {
        requests = requests.saturating_add(1);
        if requests > REQUESTS {
            return Err("hourly history: request budget exceeded".to_owned());
        }
        api(path,query)
    };
    let passed = latest("success",own,&ours,&mut bounded)?;
    let failed = latest("failure",own,&ours,&mut bounded)?;
    if let Some(run) = failed.as_ref().filter(|failed| passed.as_ref().is_none_or(|passed| failed.order() > passed.order()))
        && let Some(again) = recovered(run,true,&mut bounded,&mut log)?
    {
        return Ok((Some(run.sha.clone()),again));
    }
    if let Some(run) = passed
        && let Some(again) = recovered(&run,false,&mut bounded,&mut log)?
    {
        return Ok((Some(run.sha),again));
    }
    Ok((None,Again::default()))
}

#[cfg(test)]
mod tests;
