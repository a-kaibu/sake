//! 毎時の main の run が、実際に scope を通したときだけ後の run を取り消す。

const PAGE: usize = 100;
// 絞り込んだ GitHub の run 検索は 1,000 件が上限。
const LIMIT: usize = 1000;
const HOUR: u64 = 3600;
const REQUEST_LIMIT: usize = 12;

const RUN_QUERY: &str = r#"([.total_count, (.workflow_runs | length)] | @tsv), (.workflow_runs[] | [.id,.head_branch,.event,.status,.conclusion,(.created_at | fromdate)] | @tsv)"#;
const JOB_QUERY: &str = r#"([.total_count, (.jobs | length)]|@tsv), (.jobs[] | select(.name == "scope") | [.status, (.conclusion // "-"), (if .completed_at == null then "-" else (.completed_at | fromdate) end)] | @tsv)"#;

type Api<'a> = dyn FnMut(&str, &str) -> Result<String, String> + 'a;

fn number(s: &str) -> Result<u64, String> {
    s.parse().map_err(|_| format!("hourly: invalid number {s:?}"))
}

fn fields<const N: usize>(line: &str) -> Result<[&str; N], String> {
    line.split('\t').collect::<Vec<_>>().try_into().map_err(|_| format!("hourly: invalid row {line:?}"))
}

fn page(body: &str, offset: usize) -> Result<(usize, usize, std::str::Lines<'_>), String> {
    let mut rows = body.lines();
    let [total, count] = fields(rows.next().ok_or("hourly: missing page header")?)?;
    let total = usize::try_from(number(total)?).map_err(|_| "hourly: page total overflow")?;
    let count = usize::try_from(number(count)?).map_err(|_| "hourly: page count overflow")?;
    if count != total.saturating_sub(offset).min(PAGE) {
        return Err("hourly: incomplete or inconsistent page".to_owned());
    }
    Ok((total, count, rows))
}

fn admitted(id: u64, created: u64, now: u64, api: &mut Api<'_>) -> Result<bool, String> {
    let mut offset = 0;
    let mut expected_total = None;
    loop {
        let body = api(&format!("actions/runs/{id}/jobs?filter=all&per_page={PAGE}&page={}", offset / PAGE + 1), JOB_QUERY)?;
        let (total, count, rows) = page(&body, offset)?;
        if expected_total.replace(total).is_some_and(|old| old != total) {
            return Err("hourly: jobs changed during pagination".to_owned());
        }
        if rows.clone().count() > count {
            return Err("hourly: too many scope jobs".to_owned());
        }
        for line in rows {
            let [status, conclusion, at] = fields(line)?;
            if status == "completed" && conclusion == "success" {
                let at = number(at)?;
                if !(created..=now).contains(&at) {
                    return Err("hourly: invalid scope completion".to_owned());
                }
                // 後のジョブだけ再実行した場合、scope は前の試行で通っていることがある。
                return Ok(true);
            }
        }
        offset += count;
        if offset == total {
            return Ok(false);
        }
    }
}

/// 元の作成時刻の窓を保つ (scope を通した時刻ではない)。長い待ち時間や再実行のため、この窓より前に作った run は数えない。
pub(super) fn recent(
    own: u64,
    now: u64,
    utc: impl FnOnce(u64) -> Result<String, String>,
    mut api: impl FnMut(&str, &str) -> Result<String, String>,
) -> Result<bool, String> {
    let start = now.saturating_sub(HOUR - 1);
    let cutoff = utc(start)?;
    let mut requests = 0;
    let mut read = |path: &str, query: &str| {
        requests += 1;
        if requests > REQUEST_LIMIT {
            return Err("hourly: history request budget exceeded".to_owned());
        }
        api(path, query)
    };
    let mut totals = [None; 2];
    for offset in (0..LIMIT).step_by(PAGE) {
        let mut more = false;
        for (result, expected) in ["success", "failure"].into_iter().zip(&mut totals) {
            if expected.is_some_and(|total| offset >= total) {
                continue;
            }
            let body = read(&format!("actions/workflows/ci.yml/runs?branch=main&status={result}&created=%3E%3D{cutoff}&per_page={PAGE}&page={}", offset / PAGE + 1), RUN_QUERY)?;
            let (total, count, rows) = page(&body, offset)?;
            if expected.replace(total).is_some_and(|old| old != total) || rows.clone().count() != count {
                return Err("hourly: run history changed or incomplete".to_owned());
            }
            more |= offset + count < total;
            for line in rows {
                let [id, branch, event, status, conclusion, created] = fields(line)?;
                let (id, created) = (number(id)?, number(created)?);
                if created > now {
                    return Err("hourly: future run creation".to_owned());
                }
                if created >= start && id != own && branch == "main" && matches!(event, "push" | "schedule") && status == "completed" && conclusion == result
                    && admitted(id, created, now, &mut read)? {
                    return Ok(true);
                }
            }
        }
        if !more {
            return Ok(false);
        }
    }
    Err("hourly: workflow run search exceeded GitHub's 1,000 result limit".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1_800_000_000;
    fn utc(at: u64) -> Result<String, String> {
        assert_eq!(at, NOW - 3599);
        Ok("2027-01-15T07:00:01Z".into())
    }
    fn row(id: u64, branch: &str, event: &str, status: &str, result: &str, created: u64) -> String {
        format!("{id}\t{branch}\t{event}\t{status}\t{result}\t{created}")
    }
    fn rows(xs: &[String]) -> String {
        format!("{0}\t{0}\n{1}", xs.len(), xs.join("\n")).trim_end().to_owned()
    }
    fn ok_scope() -> String {
        format!("1\t1\ncompleted\tsuccess\t{}",NOW-1)
    }
    fn check(api: impl FnMut(&str,&str)->Result<String,String>) -> Result<bool,String> {
        recent(999,NOW,utc,api)
    }

    #[test]
    fn pending_cancelled_wrong_trigger_branch_and_self_cannot_cancel() {
        let history = rows(&[
            row(1,"main","push","queued","-",NOW-1),
            row(2,"main","push","pending","-",NOW-1),
            row(3,"main","schedule","completed","cancelled",NOW-1),
            row(4,"main","push","in_progress","-",NOW-1),
            row(5,"feature","push","completed","success",NOW-1),
            row(6,"main","pull_request","completed","success",NOW-1),
            row(999,"main","push","completed","success",NOW-1),
        ]);
        let mut calls=0;
        assert!(!check(|path,_| {
            calls+=1;
            assert!(path.contains("branch=main"));
            assert!(path.contains("created=%3E%3D2027-01-15T07:00:01Z"));
            assert!(!path.contains("/jobs?"));
            Ok(if path.contains("status=success") {history.clone()} else {"0\t0".into()})
        }).unwrap());
        assert_eq!(calls,2);
    }

    #[test]
    fn exact_original_creation_boundary_even_when_scope_is_recent() {
        for (elapsed,expected) in [(3599,true),(3600,false),(3601,false)] {
            let history=rows(&[row(1,"main","push","completed","success",NOW-elapsed)]);
            let mut queried_scope=false;
            assert_eq!(check(|path,_| Ok(if path.contains("/jobs?") {
                queried_scope=true;
                ok_scope()
            } else if path.contains("status=success") {history.clone()} else {"0\t0".into()})).unwrap(),expected);
            assert_eq!(queried_scope,expected);
        }
    }

    #[test]
    fn failure_after_passed_scope_schedule_noop_and_partial_rerun_count() {
        for (event,result) in [("push","success"),("schedule","failure")] {
            let history=rows(&[row(1,"main",event,"completed",result,NOW-30)]);
            let mut calls=0;
            assert!(check(|path,_| {
                calls+=1;
                Ok(if path.contains("/jobs?filter=all") {format!("2\t2\ncompleted\tfailure\t{}\ncompleted\tsuccess\t{}",NOW-1,NOW-10)}
                    else if path.contains(&format!("status={result}")) {history.clone()} else {"0\t0".into()})
            }).unwrap());
            assert!(calls<=3);
        }
    }

    #[test]
    fn scope_failure_pending_missing_skipped_or_cancelled_is_not_admission() {
        let history=rows(&[row(1,"main","push","completed","failure",NOW-10)]);
        for job in ["1\t1\ncompleted\tfailure\t1799999999","1\t1\nqueued\t-\t-","1\t1\ncompleted\tcancelled\t1799999999","1\t1\ncompleted\tskipped\t1799999999","1\t1"] {
            assert!(!check(|path,_| Ok(if path.contains("/jobs?"){job.into()}
                else if path.contains("status=failure"){history.clone()} else {"0\t0".into()})).unwrap());
        }
    }

    #[test]
    fn pagination_can_find_a_scope_on_later_run_and_job_pages() {
        let first=(1..=100).map(|id|row(id,"main","workflow_dispatch","completed","success",NOW-20)).collect::<Vec<_>>();
        let mut calls=0;
        assert!(check(|path,_| {
            calls+=1;
            Ok(if path.contains("/jobs?"){
                if path.ends_with("page=1"){"101\t100".into()}else{format!("101\t1\ncompleted\tsuccess\t{}",NOW-1)}
            }else if path.contains("status=failure"){"0\t0".into()}
            else if path.ends_with("page=1"){format!("101\t100\n{}",first.join("\n"))}
            else{format!("101\t1\n{}",row(101,"main","push","completed","success",NOW-20))})
        }).unwrap());
        assert_eq!(calls,5);
    }

    #[test]
    fn api_error_truncation_malformed_and_future_scope_are_explicit_errors() {
        assert!(check(|_,_| Err("network".into())).is_err());
        assert!(check(|_,_| Ok("101\t0".into())).is_err());
        assert!(check(|_,_| Ok("1\t1".into())).is_err());
        let history=rows(&[row(1,"main","push","completed","success",NOW-10)]);
        for invalid in [format!("1\t1\ncompleted\tsuccess\t{}",NOW+1),format!("1\t1\ncompleted\tsuccess\t{}",NOW-11),"0\t0\ncompleted\tsuccess\t1799999999".into()] {
            assert!(check(|path,_| Ok(if path.contains("/jobs?"){invalid.clone()}else{history.clone()})).is_err());
        }
    }

    #[test]
    fn hard_api_budget_never_silently_skips() {
        let mut requests=0;
        let err=check(|path,_| {
            requests+=1;
            let page=path.split("&page=").nth(1).unwrap().parse::<u64>().unwrap();
            let xs=(0..100).map(|i|row((page-1)*100+i+1,"main","workflow_dispatch","completed","success",NOW-1)).collect::<Vec<_>>();
            Ok(format!("1000\t100\n{}",xs.join("\n")))
        }).unwrap_err();
        assert_eq!(requests,REQUEST_LIMIT);
        assert!(err.contains("budget"),"{err}");
    }

    #[test]
    fn repeated_cancelled_runs_never_extend_window() {
        let mut accepted=NOW-7200;
        let mut actual=vec![];
        for minutes in [0,2,5,10,30,59,60,61,90,119,120] {
            let at=NOW-7200+minutes*60;
            let history=rows(&[
                row(7,"main","push","queued","-",at),
                row(8,"main","push","completed","cancelled",at),
                row(1,"main","push","completed","success",accepted),
            ]);
            let skip=recent(999,at,|_|Ok("2027-01-15T07:00:01Z".into()),|path,_|Ok(if path.contains("/jobs?"){
                format!("1\t1\ncompleted\tsuccess\t{accepted}")
            }else if path.contains("status=success"){history.clone()}else{"0\t0".into()})).unwrap();
            if !skip { accepted=at; actual.push(minutes); }
        }
        assert_eq!(actual,vec![60,120]);
    }

    #[test]
    fn search_cap_never_silently_skips() {
        let mut requests=0;
        let err=check(|path,_| {
            requests+=1;
            if path.contains("status=failure") { return Ok("0\t0".into()); }
            let page=path.split("&page=").nth(1).unwrap().parse::<u64>().unwrap();
            let xs=(0..100).map(|i|row((page-1)*100+i+1,"main","workflow_dispatch","completed","success",NOW-1)).collect::<Vec<_>>();
            Ok(format!("1001\t100\n{}",xs.join("\n")))
        }).unwrap_err();
        assert_eq!(requests,11);
        assert!(err.contains("1,000"),"{err}");
    }
}

