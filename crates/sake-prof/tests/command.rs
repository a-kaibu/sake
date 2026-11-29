//! コマンドを通しで動かす: 試験のゲストを計測して実行し、書いた記録を表・畳んだ連なり・
//! フレームグラフ・比較の全てで読む。ゲストの出力と終了コードは計測しない `sake run` と同じ。

#[cfg(test)]
mod command {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    use sake_meter::profile::Profile;
    use sake_testkit::{HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};

    fn prof(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sake-prof")).args(args).output().unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sake-prof-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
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
            assert!(stderr.contains("[段] 実行") && stderr.contains("記録を"), "{stderr}");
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
        assert!(diff.contains("[段] 参照実行器"), "{diff}");
        // 壊れた記録と誤った引数は理由を書いて 2 で終わる。
        std::fs::write(dir.join("broken.sakeprof"), "pprof\n").unwrap();
        let broken = prof(&["top", text(&dir.join("broken.sakeprof"))]);
        assert_eq!(broken.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&broken.stderr).contains("1 行目"));
        assert_eq!(prof(&["top"]).status.code(), Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
