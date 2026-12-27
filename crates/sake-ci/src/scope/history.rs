//! 取り消し済みの run に埋もれない、毎時の変更の起点。

use std::collections::BTreeMap;

use sake_ci::again::Again;

const PAGE: usize = 100;
const PAGES: usize = 2;
const ATTEMPTS: u64 = 4;
const REQUESTS: usize = 12;
const LOGS: usize = 8;
const RUNS: &str = "actions/workflows/ci.yml/runs?branch=main";
const RUN_QUERY: &str = r#"([.total_count, (.workflow_runs | length)] | @tsv), (.workflow_runs[] | [.id, .head_sha, .head_branch, .event, .status, .conclusion, (.created_at | fromdate), .run_attempt] | @tsv)"#;
const JOB_QUERY: &str = r#"([.total_count, (.jobs | length)] | @tsv), (.jobs[] | [.id, .status, .conclusion, .name] | @tsv)"#;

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
    fn order(&self) -> (u64, u64) {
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
        let (total, rows) = rows(&body, (page-1)*PAGE)?;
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
        if page*PAGE >= total {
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
    let mut failed = 0;
    for (name, job) in jobs {
        if matches!(job.conclusion.as_str(),"success" | "skipped") {
            continue;
        }
        if !failure || job.conclusion != "failure" || !(name == "flux" || name == "windows" || name == "test" || name.starts_with("test (")) {
            return Ok(None);
        }
        failed += 1;
        if failed > LOGS { return Ok(None) }
        let log = log(job.id)?;
        // 結果の途中までの記録から先へ進めない。通常の runner の終了行を確かめる。
        let ended = log.lines().any(|line| line.trim_end().ends_with("Cleaning up orphan processes"));
        if !ended || !again.read(&name, &log) {
            return Ok(None);
        }
    }
    Ok(((failed != 0) == failure).then_some(again))
}

/// 最新の失敗を復元できなければ最後の成功へ戻る。成功も確認できなければ起点を置かず全件を確認する。
pub(super) fn checked(own: u64, ours: impl Fn(&str) -> bool, mut api: impl FnMut(&str,&str) -> Result<String,String>, mut log: impl FnMut(u64) -> Result<String,String>) -> Result<(Option<String>,Again),String> {
    let mut requests=0;
    let mut bounded = |path: &str, query: &str| {
        requests+=1;
        if requests > REQUESTS {
            return Err("hourly history: request budget exceeded".to_owned());
        }
        api(path,query)
    };
    let passed = latest("success",own,&ours,&mut bounded)?;
    let failed = latest("failure",own,&ours,&mut bounded)?;
    if let Some(run) = failed.as_ref().filter(|failed| passed.as_ref().is_none_or(|passed| failed.order() > passed.order())) {
        if let Some(again) = recovered(run,true,&mut bounded,&mut log)? {
            return Ok((Some(run.sha.clone()),again));
        }
    }
    if let Some(run) = passed {
        if let Some(again) = recovered(&run,false,&mut bounded,&mut log)? {
            return Ok((Some(run.sha),again));
        }
    }
    Ok((None,Again::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    const OLD: &str = "d77c821d9d67af4e4f816e4e284f02891383b349";
    const NEW: &str = "c864c0f415789570a5840dadd8d97b3edcffce96";
    fn run(id:u64,sha:&str,result:&str,created:u64,attempt:u64)->String {
        format!("{id}\t{sha}\tmain\tpush\tcompleted\t{result}\t{created}\t{attempt}")
    }
    fn page(xs:&[String])->String {
        format!("{0}\t{0}\n{1}",xs.len(),xs.join("\n")).trim_end().to_owned()
    }
    fn jobs(xs:&[(u64,&str,&str)])->String {
        page(&xs.iter().map(|(id,result,name)|format!("{id}\tcompleted\t{result}\t{name}")).collect::<Vec<_>>())
    }
    fn windows_log(_:u64)->Result<String,String> {
        Ok("Windows 実機 の dlgspy が記録と違う\nWindows 実機 の x64shmkdir が記録と違う\nWindows 実機 の setfocusowner が記録と違う\nCleaning up orphan processes".to_owned())
    }
    #[test]
    fn rank_64_failure_is_not_hidden_by_63_cancelled_or_pending_runs() {
        let mut unfiltered=(0..63).map(|i|run(100+i,NEW,"cancelled",200+i,1)).collect::<Vec<_>>();
        unfiltered.push(run(52156887104,NEW,"failure",100,1));
        assert!(unfiltered.iter().take(50).all(|row|row.contains("\tcancelled\t")));
        let mut calls=vec![];
        let (base,again)=checked(999,|_|true,|path,_|{
            calls.push(path.to_owned());
            Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",20,1)])}
                else if path.contains("status=failure"){page(&[unfiltered[63].clone()])}
                else {jobs(&[(1,"success","scope"),(2,"failure","windows"),(3,"success","test (1)")])})
        }, windows_log).unwrap();
        assert_eq!(base.as_deref(),Some(NEW));
        assert_eq!(again.guests.iter().map(String::as_str).collect::<Vec<_>>(),["dlgspy","setfocusowner","x64shmkdir"]);
        assert_eq!(calls.len(),3);
    }
    #[test]
    fn newest_by_creation_then_id_not_status_query_order() {
        for (success_id,success_at,failure_id,failure_at,wanted) in [(20,11,11,10,OLD),(20,10,11,11,NEW),(20,10,11,10,OLD),(11,10,20,10,NEW)] {
            let (base,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(success_id,OLD,"success",success_at,1)])}
              else if path.contains("status=failure"){page(&[run(failure_id,NEW,"failure",failure_at,1)])}
              else if path.contains(&format!("/runs/{failure_id}/")){jobs(&[(1,"success","scope"),(2,"failure","windows")])}
              else {jobs(&[(1,"success","scope")])}),windows_log).unwrap();
            assert_eq!(base.as_deref(),Some(wanted));
        }
    }
    #[test]
    fn unrecoverable_newest_failure_falls_back_to_success_not_older_failure() {
        for bad in [jobs(&[(1,"failure","scope")]),jobs(&[(1,"success","scope"),(2,"failure","clippy")]),jobs(&[(1,"success","scope"),(2,"cancelled","windows")]),jobs(&[(1,"success","scope"),(2,"failure","windows")])] {
            let (base,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
              else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,1),run(2,NEW,"failure",20,1)])}
              else if path.contains("/runs/3/"){bad.clone()}
              else if path.contains("/runs/1/"){jobs(&[(1,"success","scope")])}
              else {panic!("older failure queried")}),|_|Ok("incomplete log".into())).unwrap();
            assert_eq!(base.as_deref(),Some(OLD)); assert!(again.is_empty());
        }
    }
    #[test]
    fn partial_rerun_uses_attempt_order_keeps_scope_and_unrerun_failure() {
        let (base,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[])}
           else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,2)])}
           else if path.contains("/attempts/2/"){jobs(&[(4,"success","test (1)")])}
           else if path.contains("/attempts/1/"){jobs(&[(1,"success","scope"),(2,"failure","windows"),(3,"failure","test (1)")])}
           else {panic!("unexpected request")}),|id|{assert_eq!(id,2);windows_log(id)}).unwrap();
        assert_eq!(base.as_deref(),Some(NEW));assert_eq!(again.guests.len(),3);assert!(again.tests.is_empty());
    }
    #[test]
    fn missing_scope_ambiguous_attempt_and_skipped_old_failure_do_not_advance() {
        for second in [jobs(&[(4,"success","test (1)"),(5,"success","test (1)")]),jobs(&[(4,"skipped","test (1)")])] {
            let (base,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[])}
               else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,2)])}
               else if path.contains("/attempts/2/"){second.clone()}
               else {jobs(&[(1,"success","scope"),(2,"failure","test (1)")])}),windows_log).unwrap();
            assert_eq!(base,None);
        }
        let (base,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
            else if path.contains("status=failure"){page(&[])}
            else {jobs(&[(1,"success","test (1)")])}),windows_log).unwrap();
        assert_eq!(base,None);
    }
    #[test]
    fn wrong_branch_trigger_self_and_ancestry_are_not_bases() {
        let (base,_)=checked(999,|sha|sha==OLD,|path,_|Ok(if path.contains("status=failure"){page(&[])}
            else if path.contains("status=success"){page(&[run(999,OLD,"success",50,1),run(8,OLD,"success",40,1).replace("\tmain\t","\tfeature\t"),run(7,OLD,"success",30,1).replace("\tpush\t","\tpull_request\t"),run(6,NEW,"success",20,1),run(1,OLD,"success",10,1)])}
            else {assert!(path.contains("/runs/1/"));jobs(&[(1,"success","scope")])}),windows_log).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));
    }
    #[test]
    fn filtered_page_boundaries_and_truncation() {
        let (base,_)=checked(999,|sha|sha==OLD,|path,_|Ok(if path.contains("status=failure"){page(&[])}
          else if path.contains("status=success") && path.ends_with("page=1"){format!("101\t100\n{}",(0..100).map(|i|run(200+i,NEW,"success",1000-i,1)).collect::<Vec<_>>().join("\n"))}
          else if path.contains("status=success"){format!("101\t1\n{}",run(1,OLD,"success",12,1))}
          else {jobs(&[(1,"success","scope")])}),windows_log).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));
        assert!(checked(999,|_|true,|_,_|Ok("10\t1".into()),windows_log).is_err());
        assert!(checked(999,|_|true,|_,_|Err("network".into()),windows_log).is_err());
    }

    #[test]
    fn partial_log_with_a_valid_guest_name_does_not_advance() {
        let (base,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
          else if path.contains("status=failure"){page(&[run(2,NEW,"failure",20,1)])}
          else if path.contains("/runs/2/"){jobs(&[(1,"success","scope"),(2,"failure","windows")])}
          else {jobs(&[(1,"success","scope")])}),|_|Ok("Windows 実機 の dlgspy が記録と違う".into())).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));
    }

    #[test]
    fn successful_scope_only_noop_is_a_valid_ancestral_base() {
        let (base,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
          else if path.contains("status=failure"){page(&[])}
          else {jobs(&[(1,"success","scope"),(2,"skipped","test (1)"),(3,"skipped","windows")])}),|_|panic!("success has no failure log")).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));assert!(again.is_empty());
    }
    #[test]
    fn more_than_two_filtered_pages_without_an_ancestor_fails_explicitly() {
        let mut calls=0;
        let err=checked(999,|_|false,|path,_|{
            calls+=1;
            let offset=if path.ends_with("page=1"){0}else{100};
            Ok(format!("201\t100\n{}",(offset..offset+100).map(|i|run(1000-i,NEW,"success",1000-i,1)).collect::<Vec<_>>().join("\n")))
        },windows_log).unwrap_err();
        assert_eq!(calls,2);assert!(err.contains("page budget"));
    }
}

