//! 取り消し済みの run に埋もれない、毎時の変更の起点。

use std::collections::BTreeMap;

use sake_ci::again::Again;

const PAGE: usize = 100;
const PAGES: usize = 2;
const ATTEMPTS: u64 = 4;
const FAILURES: usize = 3;
const REQUESTS: usize = 12;
const LOGS: usize = 8;
const RUNS: &str = "actions/workflows/ci.yml/runs?branch=main";
const RUN_QUERY: &str = r"([.total_count, (.workflow_runs | length)] | @tsv), (.workflow_runs[] | [.id, .head_sha, .head_branch, .event, .status, .conclusion, (.created_at | fromdate), .run_attempt] | @tsv)";
const JOB_QUERY: &str = r"([.total_count, (.jobs | length)] | @tsv), (.jobs[] | [.id, .status, .conclusion, .name] | @tsv)";

/// CI の色付きログを gh の端末向けの制限で拒まない。
pub(super) fn log_args(repo: &str, id: u64, allow: bool) -> Vec<String> {
    let mut args = vec!["api".to_owned()];
    if allow {
        args.push("--allow-escape-sequences".to_owned());
    }
    args.push(format!("repos/{repo}/actions/jobs/{id}/logs"));
    args
}

pub(super) enum LogError {
    UnsupportedFlag,
    /// ログそのものが無い。runner との通信が切れたジョブは、いつまでも 404 になる。
    Missing,
    Failed(String),
}

fn unsupported_flag(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).lines().next() == Some("unknown flag: --allow-escape-sequences")
}

/// 応答の生バイトを標準出力や標準エラーに書かない。
pub(super) fn log_result(allow: bool, success: bool, status: impl std::fmt::Display, stdout: Vec<u8>, stderr: &[u8]) -> Result<Vec<u8>, LogError> {
    if success {
        Ok(stdout)
    } else if allow && unsupported_flag(stderr) {
        Err(LogError::UnsupportedFlag)
    } else if String::from_utf8_lossy(stderr).lines().any(|line| line.trim_end().ends_with("HTTP 404")) {
        Err(LogError::Missing)
    } else {
        Err(LogError::Failed(format!("gh が失敗した ({status})")))
    }
}

/// 古い gh は旗そのものを知らない場合だけ、元の呼び出しを一度試す。
pub(super) fn read_log_with(mut read: impl FnMut(bool) -> Result<Vec<u8>, LogError>) -> Result<Option<String>, String> {
    let done = match read(true) {
        Err(LogError::UnsupportedFlag) => read(false),
        other => other,
    };
    match done {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(LogError::Missing) => Ok(None),
        Err(LogError::UnsupportedFlag) => Err("gh のログを取る旗が使えない".to_owned()),
        Err(LogError::Failed(error)) => Err(error),
    }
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
fn latest(result: &str, own: u64, limit: usize, ours: &impl Fn(&str) -> bool, api: &mut Api<'_>) -> Result<Vec<Run>, String> {
    let mut total_before = None;
    let mut last_created = u64::MAX;
    let mut best: Vec<Run> = Vec::new();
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
            if best.len() == limit && best.last().is_some_and(|run| run.created > created) {
                return Ok(best);
            }
            if id == own || branch != "main" || !matches!(event, "push" | "schedule" | "workflow_dispatch")
                || status != "completed" || conclusion != result {
                continue;
            }
            if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) || id == 0 || attempt == 0 {
                return Err("hourly history: invalid run identity".to_owned());
            }
            if ours(sha) {
                if best.iter().any(|run| run.id == id) {
                    return Err("hourly history: repeated run identity".to_owned());
                }
                best.push(Run { id, sha:sha.to_owned(), created, attempt });
                best.sort_unstable_by_key(|run| std::cmp::Reverse(run.order()));
                best.truncate(limit);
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
    Ok(Some(effective))
}

enum Recovery {
    /// 試験と照合の足し直しと、性能のゲートが落ちたか。
    Checked(Again, bool),
    Unadmitted,
    Unknown,
}

fn recovered(run: &Run, failure: bool, api: &mut Api<'_>, log: &mut impl FnMut(u64) -> Result<Option<String>,String>) -> Result<Recovery, String> {
    let Some(jobs) = jobs(run, failure, api)? else { return Ok(Recovery::Unknown) };
    let scope = jobs.get("scope").map(|job| job.conclusion.as_str());
    // 最初の試行で scope だけが落ち、他の全ジョブが飛ばされた run は、一度も検査を始めていない。
    // その手前の起点を使えば、この run の変更も差分に残る。再実行や曖昧な記録は飛ばさない。
    if failure && run.attempt == 1 && scope == Some("failure") && jobs.len() > 1
        && jobs.iter().all(|(name, job)| name == "scope" || job.conclusion == "skipped")
    {
        return Ok(Recovery::Unadmitted);
    }
    if scope != Some("success") {
        return Ok(Recovery::Unknown);
    }
    let mut again = Again::default();
    let mut failed = 0_usize;
    let mut slower = false;
    for (name, job) in jobs {
        if matches!(job.conclusion.as_str(),"success" | "skipped") {
            continue;
        }
        // 性能のゲートは、通るまで自分の起点を進めないだけでよい。試験と照合の起点まで戻すと、毎回の run が同じ範囲を確かめ直す。
        if failure && job.conclusion == "failure" && (name == "bench" || name.starts_with("bench (")) {
            slower = true;
            continue;
        }
        if !failure || job.conclusion != "failure" || !(name == "flux" || name == "windows" || name == "trials" || name == "test" || name.starts_with("test (")) {
            return Ok(Recovery::Unknown);
        }
        failed = failed.saturating_add(1);
        if failed > LOGS { return Ok(Recovery::Unknown) }
        let Some(log) = log(job.id)? else { return Ok(Recovery::Unknown) };
        // 結果の途中までの記録から先へ進めない。通常の runner の終了行を確かめる。
        let ended = log.lines().any(|line| line.trim_end().ends_with("Cleaning up orphan processes"));
        if !ended || !again.read(&name, &log) {
            return Ok(Recovery::Unknown);
        }
    }
    // ログの名前を後のジョブへ渡すので、制御文字の残る記録からは先へ進めない。
    let known = (failed != 0 || slower) == failure && !again.written().chars().any(char::is_control);
    Ok(if known { Recovery::Checked(again, slower) } else { Recovery::Unknown })
}

/// 検査を始めなかった失敗だけを飛ばす (最大三件)。他の失敗は復元できなければ最後の成功へ戻る。
/// 成功も確認できなければ起点を置かず全件を確認する。二つ目は性能のゲートの起点で、ゲートが落ちた run からは最後の成功のまま。
pub(super) fn checked(own: u64, ours: impl Fn(&str) -> bool, mut api: impl FnMut(&str,&str) -> Result<String,String>, mut log: impl FnMut(u64) -> Result<Option<String>,String>) -> Result<(Option<String>,Option<String>,Again),String> {
    let mut requests=0_usize;
    let mut bounded = |path: &str, query: &str| {
        requests = requests.saturating_add(1);
        if requests > REQUESTS {
            return Err("hourly history: request budget exceeded".to_owned());
        }
        api(path,query)
    };
    let passed = latest("success",own,1,&ours,&mut bounded)?.pop();
    let failed = latest("failure",own,FAILURES,&ours,&mut bounded)?;
    for run in failed.into_iter().take_while(|failed| passed.as_ref().is_none_or(|passed| failed.order() > passed.order())) {
        match recovered(&run,true,&mut bounded,&mut log)? {
            Recovery::Checked(again, false) => return Ok((Some(run.sha.clone()),Some(run.sha),again)),
            // 比べる相手の無い性能のゲートは一つ前としか比べられないので、成功が無ければ起点を置かない。
            Recovery::Checked(again, true) => match &passed {
                Some(passed) => return Ok((Some(run.sha),Some(passed.sha.clone()),again)),
                None => break,
            },
            Recovery::Unadmitted => {},
            Recovery::Unknown => break,
        }
    }
    if let Some(run) = passed
        && let Recovery::Checked(again, _) = recovered(&run,false,&mut bounded,&mut log)?
    {
        return Ok((Some(run.sha.clone()),Some(run.sha),again));
    }
    Ok((None,None,Again::default()))
}

#[cfg(test)]
mod tests;
