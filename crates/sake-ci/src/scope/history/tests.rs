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
fn windows_log(_:u64)->Result<Option<String>,String> {
    Ok(Some("Windows 実機 の dlgspy が記録と違う\nWindows 実機 の x64shmkdir が記録と違う\nWindows 実機 の setfocusowner が記録と違う\nCleaning up orphan processes".to_owned()))
}
#[test]
fn rank_64_failure_is_not_hidden_by_63_cancelled_or_pending_runs() {
    let mut unfiltered=(0..63).map(|i|run(100+i,NEW,"cancelled",200+i,1)).collect::<Vec<_>>();
    unfiltered.push(run(52_156_887_104,NEW,"failure",100,1));
    assert!(unfiltered.iter().take(50).all(|row|row.contains("\tcancelled\t")));
    let mut calls=vec![];
    let (base,_,again)=checked(999,|_|true,|path,_|{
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
        let (base,_,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(success_id,OLD,"success",success_at,1)])}
          else if path.contains("status=failure"){page(&[run(failure_id,NEW,"failure",failure_at,1)])}
          else if path.contains(&format!("/runs/{failure_id}/")){jobs(&[(1,"success","scope"),(2,"failure","windows")])}
          else {jobs(&[(1,"success","scope")])}),windows_log).unwrap();
        assert_eq!(base.as_deref(),Some(wanted));
    }
}
#[test]
fn unrecoverable_newest_failure_falls_back_to_success_not_older_failure() {
    for bad in [jobs(&[(1,"failure","scope")]),jobs(&[(1,"success","scope"),(2,"failure","clippy")]),jobs(&[(1,"success","scope"),(2,"cancelled","windows")]),jobs(&[(1,"success","scope"),(2,"failure","windows")])] {
        let (base,_,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
          else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,1),run(2,NEW,"failure",20,1)])}
          else if path.contains("/runs/3/"){bad.clone()}
          else if path.contains("/runs/1/"){jobs(&[(1,"success","scope")])}
          else {panic!("older failure queried")}),|_|Ok(Some("incomplete log".into()))).unwrap();
        assert_eq!(base.as_deref(),Some(OLD)); assert!(again.is_empty());
    }
}
#[test]
fn partial_rerun_uses_attempt_order_keeps_scope_and_unrerun_failure() {
    let (base,_,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[])}
       else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,2)])}
       else if path.contains("/attempts/2/"){jobs(&[(4,"success","test (1)")])}
       else if path.contains("/attempts/1/"){jobs(&[(1,"success","scope"),(2,"failure","windows"),(3,"failure","test (1)")])}
       else {panic!("unexpected request")}),|id|{assert_eq!(id,2);windows_log(id)}).unwrap();
    assert_eq!(base.as_deref(),Some(NEW));assert_eq!(again.guests.len(),3);assert!(again.tests.is_empty());
}
#[test]
fn missing_scope_ambiguous_attempt_and_skipped_old_failure_do_not_advance() {
    for second in [jobs(&[(4,"success","test (1)"),(5,"success","test (1)")]),jobs(&[(4,"skipped","test (1)")])] {
        let (base,_,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[])}
           else if path.contains("status=failure"){page(&[run(3,NEW,"failure",30,2)])}
           else if path.contains("/attempts/2/"){second.clone()}
           else {jobs(&[(1,"success","scope"),(2,"failure","test (1)")])}),windows_log).unwrap();
        assert_eq!(base,None);
    }
    let (base,_,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
        else if path.contains("status=failure"){page(&[])}
        else {jobs(&[(1,"success","test (1)")])}),windows_log).unwrap();
    assert_eq!(base,None);
}
#[test]
fn wrong_branch_trigger_self_and_ancestry_are_not_bases() {
    let (base,_,_)=checked(999,|sha|sha==OLD,|path,_|Ok(if path.contains("status=failure"){page(&[])}
        else if path.contains("status=success"){page(&[run(999,OLD,"success",50,1),run(8,OLD,"success",40,1).replace("\tmain\t","\tfeature\t"),run(7,OLD,"success",30,1).replace("\tpush\t","\tpull_request\t"),run(6,NEW,"success",20,1),run(1,OLD,"success",10,1)])}
        else {assert!(path.contains("/runs/1/"));jobs(&[(1,"success","scope")])}),windows_log).unwrap();
    assert_eq!(base.as_deref(),Some(OLD));
}
#[test]
fn filtered_page_boundaries_and_truncation() {
    let (base,_,_)=checked(999,|sha|sha==OLD,|path,_|Ok(if path.contains("status=failure"){page(&[])}
      else if path.contains("status=success") && path.ends_with("page=1"){format!("101\t100\n{}",(0..100).map(|i|run(200+i,NEW,"success",1000-i,1)).collect::<Vec<_>>().join("\n"))}
      else if path.contains("status=success"){format!("101\t1\n{}",run(1,OLD,"success",12,1))}
      else {jobs(&[(1,"success","scope")])}),windows_log).unwrap();
    assert_eq!(base.as_deref(),Some(OLD));
    assert!(checked(999,|_|true,|_,_|Ok("10\t1".into()),windows_log).is_err());
    assert!(checked(999,|_|true,|_,_|Err("network".into()),windows_log).is_err());
}

#[test]
fn partial_log_with_a_valid_guest_name_does_not_advance() {
    let (base,_,_)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
      else if path.contains("status=failure"){page(&[run(2,NEW,"failure",20,1)])}
      else if path.contains("/runs/2/"){jobs(&[(1,"success","scope"),(2,"failure","windows")])}
      else {jobs(&[(1,"success","scope")])}),|_|Ok(Some("Windows 実機 の dlgspy が記録と違う".into()))).unwrap();
    assert_eq!(base.as_deref(),Some(OLD));
}

#[test]
fn successful_scope_only_noop_is_a_valid_ancestral_base() {
    let (base,_,again)=checked(999,|_|true,|path,_|Ok(if path.contains("status=success"){page(&[run(1,OLD,"success",10,1)])}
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

#[test]
fn log_args_only_allow_escapes_for_the_captured_raw_log() {
    assert_eq!(log_args("a-kaibu/sake", 52_156_887_104, true), ["api", "--allow-escape-sequences", "repos/a-kaibu/sake/actions/jobs/52156887104/logs"]);
    assert_eq!(log_args("a-kaibu/sake", 52_156_887_104, false), ["api", "repos/a-kaibu/sake/actions/jobs/52156887104/logs"]);
}

#[test]
fn colored_log_recovers_but_control_bytes_in_names_do_not_advance() {
    for (log, wanted) in [
        ("Z \u{1b}[31;1m FAIL\u{1b}[0m [0.1s] \u{1b}[35;1msake::guests\u{1b}[0m x64shmkdir::the_default_host_matches_windows\nCleaning up orphan processes", Some(NEW)),
        ("Windows 実機 の bad\u{7}name が記録と違う\nCleaning up orphan processes", Some(OLD)),
    ] {
        let (base,_,again)=checked(999, |_| true, |path, _| Ok(if path.contains("status=success") { page(&[run(1, OLD, "success", 10, 1)]) }
            else if path.contains("status=failure") { page(&[run(2, NEW, "failure", 20, 1)]) }
            else if path.contains("/runs/2/") { jobs(&[(1, "success", "scope"), (2, "failure", if wanted == Some(NEW) { "test (1)" } else { "windows" })]) }
            else { jobs(&[(1, "success", "scope")]) }), |_| Ok(Some(log.to_owned()))).unwrap();
        assert_eq!(base.as_deref(), wanted);
        assert_eq!(again.tests.len(), usize::from(wanted == Some(NEW)));
        assert!(again.guests.is_empty());
    }
}

#[test]
fn only_the_old_cli_unknown_flag_retries_without_it() {
    assert!(unsupported_flag(b"unknown flag: --allow-escape-sequences\n\nUsage: gh api"));
    assert!(!unsupported_flag(b"gh: authentication failed\nunknown flag: --allow-escape-sequences"));
    assert!(!unsupported_flag(b"the response contains terminal escape sequences; pass --allow-escape-sequences to output it anyway"));
    let raw = b"raw\x1b[31m log\x1b[0m";
    let flag = b"unknown flag: --allow-escape-sequences\n\nUsage: gh api";
    assert!(matches!(log_result(true, false, 1, Vec::new(), flag), Err(LogError::UnsupportedFlag)));
    assert!(matches!(log_result(false, false, 1, Vec::new(), flag), Err(LogError::Failed(_))));
    assert!(matches!(log_result(true, false, 1, Vec::new(), raw), Err(LogError::Failed(text)) if !text.contains('\u{1b}')));
    assert!(matches!(log_result(true, true, 0, raw.to_vec(), flag), Ok(bytes) if bytes == raw));
    for old in [false, true] {
        let mut calls = Vec::new();
        let text = read_log_with(|allow| {
            calls.push(allow);
            if old && allow { Err(LogError::UnsupportedFlag) } else { Ok(b"raw\x1b[31m log\x1b[0m".to_vec()) }
        }).unwrap();
        assert_eq!(text.as_deref().map(str::as_bytes), Some(&b"raw\x1b[31m log\x1b[0m"[..]));
        assert_eq!(calls, if old { vec![true, false] } else { vec![true] });
    }
    let mut calls = Vec::new();
    assert!(read_log_with(|allow| { calls.push(allow); Err(LogError::Failed("network".into())) }).is_err());
    assert_eq!(calls, [true]);
}

#[test]
fn actual_failed_scope_with_all_other_jobs_skipped_leaves_prior_failed_base() {
    const SCOPE_FAILED: &str = "80eb86a0535c1f661b6c693cf5059e31eafe32e3";
    const RECOVERABLE: &str = "5a289e3a09e597f045a9f8507783caeb39ef524b";
    let mut requested = Vec::new();
    let (base,_,again)=checked(52_192_971_702, |_| true, |path,_| {
        requested.push(path.to_owned());
        Ok(if path.contains("status=success") { page(&[run(52_011_645_166,OLD,"success",10,1)]) }
            else if path.contains("status=failure") { page(&[run(52_182_155_459,SCOPE_FAILED,"failure",40,1),run(52_174_204_275,RECOVERABLE,"failure",30,1),run(52_156_887_104,NEW,"failure",20,1)]) }
            else if path.contains("/runs/52182155459/") { jobs(&[(161_382_552_912,"failure","scope"),(161_382_715_040,"skipped","windows"),(161_382_715_364,"skipped","test")]) }
            else if path.contains("/runs/52174204275/") { jobs(&[(161_336_208_693,"success","scope"),(161_338_092_198,"failure","windows"),(161_338_092_241,"failure","test (1)"),(161_338_092_289,"failure","test (3)")]) }
            else { panic!("unexpected request {path}") })
    }, |id| Ok(Some(match id {
        161_338_092_198 => "Windows 実機 の rawmsg が記録と違う\nCleaning up orphan processes",
        161_338_092_241 => "Z      FAIL [ 0.070s] sake::guests x64shmkdir::the_default_host_matches_windows\nCleaning up orphan processes",
        161_338_092_289 => "Z      FAIL [ 1.092s] sake::guests x64shmkdir::any_working_host_matches_windows\nCleaning up orphan processes",
        _ => panic!("unexpected log {id}"),
    }.to_owned()))).unwrap();
    assert_eq!(base.as_deref(),Some(RECOVERABLE));
    assert_eq!(again.guests.iter().map(String::as_str).collect::<Vec<_>>(),["rawmsg"]);
    assert_eq!(again.tests.iter().map(|test| test.name.as_str()).collect::<Vec<_>>(),["x64shmkdir::any_working_host_matches_windows","x64shmkdir::the_default_host_matches_windows"]);
    assert_eq!(requested.len(),4);
}

#[test]
fn failed_scope_with_selected_or_incomplete_jobs_never_skips_back() {
    for newest in [
        jobs(&[(1,"failure","scope"),(2,"success","windows")]),
        jobs(&[(1,"failure","scope"),(2,"cancelled","windows")]),
        jobs(&[(1,"failure","scope"),(2,"failure","windows")]),
        jobs(&[(1,"failure","scope"),(2,"skipped","windows"),(3,"skipped","windows")]),
        "2\t2\n1\tcompleted\tfailure\tscope\n2\tin_progress\tskipped\twindows".to_owned(),
        jobs(&[(2,"skipped","windows")]),
        page(&[]),
    ] {
        let (base,_,again)=checked(999,|_|true,|path,_| Ok(if path.contains("status=success") {page(&[run(1,OLD,"success",10,1)])}
            else if path.contains("status=failure") {page(&[run(3,NEW,"failure",30,1),run(2,NEW,"failure",20,1)])}
            else if path.contains("/runs/3/") {newest.clone()}
            else if path.contains("/runs/1/") {jobs(&[(1,"success","scope")])}
            else {panic!("older failure queried")}),|_|panic!("no logs")).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));
        assert!(again.is_empty());
    }
}

#[test]
fn no_admission_is_not_proven_through_a_rerun_or_missing_attempt() {
    for first in [page(&[]), jobs(&[(1,"failure","scope"),(2,"skipped","windows")]),jobs(&[(1,"success","scope"),(2,"failure","windows")])] {
        let (base,_,again)=checked(999,|_|true,|path,_| Ok(if path.contains("status=success") {page(&[run(1,OLD,"success",10,1)])}
            else if path.contains("status=failure") {page(&[run(3,NEW,"failure",30,2),run(2,NEW,"failure",20,1)])}
            else if path.contains("/attempts/2/") {jobs(&[(3,"failure","scope"),(4,"skipped","windows")])}
            else if path.contains("/attempts/1/") {first.clone()}
            else if path.contains("/runs/1/") {jobs(&[(1,"success","scope")])}
            else {panic!("older failure queried")}),|_|panic!("no logs")).unwrap();
        assert_eq!(base.as_deref(),Some(OLD));
        assert!(again.is_empty());
    }
}

#[test]
fn three_unadmitted_failures_fall_back_without_querying_a_fourth() {
    let mut calls = 0_usize;
    let (base,_,again)=checked(999,|_|true,|path,_| {
        calls = calls.saturating_add(1);
        Ok(if path.contains("status=success") {page(&[run(1,OLD,"success",10,1)])}
            else if path.contains("status=failure") {page(&[run(5,NEW,"failure",40,1),run(4,NEW,"failure",30,1),run(3,NEW,"failure",20,1),run(2,NEW,"failure",15,1)])}
            else if path.contains("/runs/1/") {jobs(&[(1,"success","scope")])}
            else if path.contains("/runs/2/") {panic!("failure limit exceeded")}
            else {jobs(&[(1,"failure","scope"),(2,"skipped","windows")])})
    },|_|panic!("no logs")).unwrap();
    assert_eq!(base.as_deref(),Some(OLD));
    assert!(again.is_empty());
    assert_eq!(calls,6);
}

#[test]
fn older_failures_are_not_recovered_past_the_latest_success_or_same_second_id() {
    let (base,_,again)=checked(999,|_|true,|path,_| Ok(if path.contains("status=success") {page(&[run(3,OLD,"success",20,1)])}
        else if path.contains("status=failure") {page(&[run(4,NEW,"failure",20,1),run(2,NEW,"failure",20,1),run(1,NEW,"failure",10,1)])}
        else if path.contains("/runs/4/") {jobs(&[(1,"failure","scope"),(2,"skipped","windows")])}
        else if path.contains("/runs/3/") {jobs(&[(1,"success","scope")])}
        else {panic!("older failure queried")}),|_|panic!("no logs")).unwrap();
    assert_eq!(base.as_deref(),Some(OLD));
    assert!(again.is_empty());
}

/// runner との通信が切れたジョブのログは、いつまでも 404 になる。起点を決める job を落とさず、最後の成功へ戻る。
#[test]
fn a_failed_job_without_a_log_falls_back_to_the_last_success() {
    let gone = read_log_with(|allow| log_result(allow, false, 1, Vec::new(), b"gh: HTTP 404\n")).unwrap();
    assert_eq!(gone, None);
    assert!(matches!(log_result(true, false, 1, Vec::new(), b"gh: HTTP 502\n"), Err(LogError::Failed(_))));
    let (base,_,again)=checked(999, |_| true, |path, _| Ok(if path.contains("status=success") { page(&[run(1, OLD, "success", 10, 1)]) }
        else if path.contains("status=failure") { page(&[run(3, NEW, "failure", 30, 1)]) }
        else if path.contains("/runs/3/") { jobs(&[(1, "success", "scope"), (2, "failure", "flux")]) }
        else { jobs(&[(1, "success", "scope")]) }), |_| Ok(None)).unwrap();
    assert_eq!(base.as_deref(), Some(OLD));
    assert!(again.is_empty());
}

/// 性能のゲートだけが落ちた run からは、試験と照合の起点を進め、性能の起点は最後の成功のままにする。
#[test]
fn a_failed_bench_holds_only_the_bench_base() {
    let start = |success: &[String]| checked(999, |_| true, |path, _| Ok(if path.contains("status=success") { page(success) }
        else if path.contains("status=failure") { page(&[run(3, NEW, "failure", 30, 1)]) }
        else if path.contains("/runs/3/") { jobs(&[(1, "success", "scope"), (2, "failure", "bench (counts)")]) }
        else { jobs(&[(1, "success", "scope")]) }), |_| panic!("bench has no log to read")).unwrap();
    let (base, bench, again) = start(&[run(1, OLD, "success", 10, 1)]);
    assert_eq!((base.as_deref(), bench.as_deref()), (Some(NEW), Some(OLD)));
    assert!(again.is_empty());
    let (base, bench, _) = start(&[]);
    assert_eq!((base, bench), (None, None));
}
