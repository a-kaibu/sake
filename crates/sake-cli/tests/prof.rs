//! `sake prof` を通しで動かす: 試験のゲストを計測して実行し、書いた記録を表・畳んだ連なり・
//! フレームグラフ・比較の全てで読む。ゲストの出力と終了コードは計測しない `sake run` と同じ。

#[cfg(test)]
mod prof {
    use std::path::Path;
    use std::process::{Command, Output};

    use sake_harness::Scratch;
    use sake_meter::profile::Profile;
    use sake_testkit::{HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};

    fn prof(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sake")).arg("prof").args(args).output().unwrap()
    }

    fn scratch(name: &str) -> Scratch {
        let dir = Scratch::new(&format!("prof-{name}")).unwrap();
        std::fs::write(dir.join("headless.exe"), HEADLESS).unwrap();
        std::fs::write(dir.join("data.txt"), HEADLESS_DATA).unwrap();
        dir
    }

    fn text(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    #[test]
    fn a_profiled_run_writes_a_profile_that_every_reader_reads() {
        let dir = scratch("run");
        let exe = dir.join("headless.exe");
        let mut profiles = Vec::new();
        for engine in ["reference", "optimizing"] {
            let out = dir.join(format!("{engine}.sakeprof"));
            let ran = prof(&["run", text(&exe), "-o", text(&out), "--engine", engine, "--every", "2000"]);
            assert_eq!(ran.status.code(), Some(i32::try_from(HEADLESS_EXIT & 0xff).unwrap()), "{}", String::from_utf8_lossy(&ran.stderr));
            assert_eq!(String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
            let stderr = String::from_utf8_lossy(&ran.stderr);
            // 終わると triage の JSON (一行) を書く。
            assert!(stderr.lines().any(|line| line.starts_with("{\"end\":\"Exited") && line.contains("\"phases\":[")) && stderr.contains("記録を"), "{stderr}");
            let profile = Profile::read(&std::fs::read_to_string(&out).unwrap()).unwrap();
            assert_eq!(profile.meta.unbalanced, 0);
            // 確保を数えている (計測した実行は確保する)。
            assert!(profile.rows.iter().any(|row| row.allocs > 0));
            assert!(profile.total_steps() > 0);
            profiles.push(out);
        }
        let [reference, optimizing] = [&profiles[0], &profiles[1]];
        let top = prof(&["top", text(optimizing), "--kind", "段", "-n", "50"]);
        let top = String::from_utf8_lossy(&top.stdout);
        assert!(top.contains("[段] 持ち上げ(SSA)") && top.contains("[段] 読み込み(instantiate)"), "{top}");
        let by_steps = prof(&["top", text(reference), "--by", "steps", "--kind", "ゲスト"]);
        assert!(String::from_utf8_lossy(&by_steps.stdout).contains("[ゲスト] headless.exe+0x"));
        let folded = prof(&["folded", text(reference), "--by", "steps"]);
        assert!(String::from_utf8_lossy(&folded.stdout).lines().all(|line| line.rsplit_once(' ').is_some_and(|(_, n)| n.parse::<u64>().is_ok())));
        let html = dir.join("flame.html");
        let flame = prof(&["flame", text(optimizing), "-o", text(&html)]);
        assert!(flame.status.success());
        assert!(std::fs::read_to_string(&html).unwrap().contains("[段] 実行"));
        let diff = prof(&["diff", text(reference), text(optimizing), "--by", "steps"]);
        let diff = String::from_utf8_lossy(&diff.stdout);
        // 数の並びの違い (参照実行器は翻訳しないのでブロックが無い) と、枠ごとの違い。
        assert!(diff.contains("blocks.count: 0 → ") && diff.contains("[参照実行]"), "{diff}");
        let report = dir.join("report.html");
        assert!(prof(&["report", text(optimizing), "-o", text(&report)]).status.success());
        let page = std::fs::read_to_string(&report).unwrap();
        assert!(page.contains("id=\"blocks\"") && page.contains("headless.exe+0x"), "レポートに熱いブロックが無い");
        let triage = prof(&["triage", text(optimizing), "-n", "3"]);
        let triage = String::from_utf8_lossy(&triage.stdout);
        assert!(triage.starts_with("{\"end\":") && triage.contains("\"blocks\":[{\"at\":\"headless.exe+0x") && triage.contains("\"stats\":{"), "{triage}");
        let summary = prof(&["summary", text(optimizing)]);
        let summary = String::from_utf8_lossy(&summary.stdout);
        assert!(summary.starts_with("end ") && summary.contains("\nstat.jit.compiled ") && summary.contains("\nsteps.total "), "{summary}");
        // 壊れた記録と誤った引数は理由を書いて 2 で終わる。
        std::fs::write(dir.join("broken.sakeprof"), "pprof\n").unwrap();
        let broken = prof(&["top", text(&dir.join("broken.sakeprof"))]);
        assert_eq!(broken.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&broken.stderr).contains("1 行目"));
        assert_eq!(prof(&["top"]).status.code(), Some(2));
    }

    /// 記録しながら計測した実行を、再生しながら計測できる (記録は実行器を照らすので同じ実行器で)。同じ入力なのでゲストの命令の数と
    /// 終わり方は同じ。記録と違う実行ファイルの再生は 3 で終わる。
    #[test]
    fn a_recorded_run_is_replayed_under_the_profiler() {
        let dir = scratch("replay");
        let exe = dir.join("headless.exe");
        let (trace, first, second) = (dir.join("run.trace"), dir.join("first.sakeprof"), dir.join("second.sakeprof"));
        let ran = prof(&["run", text(&exe), "-o", text(&first), "--engine", "reference", "--record", text(&trace), "--args", "kernel32!*", "--args-limit", "2"]);
        assert_eq!(ran.status.code(), Some(i32::try_from(HEADLESS_EXIT & 0xff).unwrap()), "{}", String::from_utf8_lossy(&ran.stderr));
        assert!(String::from_utf8_lossy(&std::fs::read(&trace).unwrap()).starts_with("sake-trace "));
        let replayed = prof(&["replay", text(&exe), text(&trace), "-o", text(&second), "--engine", "reference", "--every", "500"]);
        assert_eq!(replayed.status.code(), Some(0), "{}", String::from_utf8_lossy(&replayed.stderr));
        let read = |path: &Path| Profile::read(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (first, second) = (read(&first), read(&second));
        assert_eq!(first.total_steps(), second.total_steps());
        // 引数は kernel32 の API だけ、一つにつき 2 回まで。
        let calls: Vec<&str> = first.timeline.iter().filter_map(|timed| if let sake_meter::event::Mark::Call { api, .. } = &timed.mark { Some(api.as_str()) } else { None }).collect();
        assert!(!calls.is_empty() && calls.iter().all(|api| api.starts_with("kernel32!")), "{calls:?}");
        for api in &calls {
            assert!(calls.iter().filter(|other| *other == api).count() <= 2, "{api}");
        }
        std::fs::write(dir.join("other.exe"), sake_testkit::COMPUTE).unwrap();
        let other = prof(&["replay", text(&dir.join("other.exe")), text(&trace), "-o", text(&dir.join("x.sakeprof"))]);
        assert_eq!(other.status.code(), Some(3), "{}", String::from_utf8_lossy(&other.stderr));
    }
}
