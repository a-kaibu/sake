//! 本物の macOS 26 が 14,509 件の操作の列に出した答えと比べる。
//!
//! tests/macos のファイルは komodaru/kikizake の mac/cases と mac/golden から、`case 名前` と `操作 = 答え` の行に
//! まとめたもの。どの列も、権限 0700 の空のディレクトリから、記述子 0・1・2 だけが開いた普通の利用者として始まる。
//! 答えは、成功ならその値、失敗なら `errno` とその番号。

#[cfg(test)]
mod macos {
    mod refused;
    mod watched;
    mod kept;
    mod answers;
    use self::answers::*;

    use sake_ordered::BTreeSet;
    use std::fmt::Write as _;

    use proptest::prelude::*;
    use sake_files::store::{ContentId, InMemory, Side, Space, Store, StoreError};
    use sake_files::{Access, Case, Answer, Create, Failure, Files, From, Identity, Kind, LastLink, Open, Path, Process, Refusal, Replace, Rules, Shown, Start, Stamp, Stat, Status, Time, Times, Touch, Watched, Whence};

    const SUITES: [&str; 5] = [
        include_str!("macos/open.txt"),
        include_str!("macos/names.txt"),
        include_str!("macos/descriptors.txt"),
        include_str!("macos/rights.txt"),
        include_str!("macos/programs.txt"),
    ];

    /// 四つの時刻を変える呼び出しと、utimes の列。
    const TIMES: &str = include_str!("macos/times.txt");
    /// 列の始まりの秒。`tick` で一秒進む。記録の `old` はこれより前。
    const EPOCH: i64 = 1_000_000_000;
    /// 穴のあるファイルの塊の列。
    const SPACE: &str = include_str!("macos/space.txt");
    /// 列挙の列のうち、ASCII でない名前に当たるものの数。
    const NAMES_UNMEASURED: usize = 44;
    /// ディレクトリの列挙の列。
    const LISTS: &str = include_str!("macos/lists.txt");

    /// 本物の利用者。試験のディレクトリのグループには入っていない。
    const USER: Identity = Identity { user: 501, group: 20 };

    fn room() -> InMemory {
        InMemory::new(1 << 24)
    }

    fn system<S: Store>(store: S) -> Files<S> {
        let start = Start { process: Process(2), identity: USER, root: Identity { user: 501, group: 0 }, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: EPOCH - 1, nanos: 0 } };
        let mut files = Files::new(Rules::MACOS, start, store);
        for fd in 0..3 {
            files.attach(fd, 7, Access::ReadWrite).unwrap();
        }
        files.set_now(Time { seconds: EPOCH, nanos: 0 });
        files
    }

    /// 全ての列の全ての操作に macOS と同じに答え、どの操作の後でも内部の表が合っている。
    #[test]
    fn every_case_answers_as_macos_did() {
        assert_eq!(compare(&SUITES), (14_509, 0, Vec::new()));
    }

    /// ディレクトリの列挙の順・位置・終わりは macOS と同じ。ASCII でない名前の列は、比べ方を確かめていないので、そこで止める。
    #[test]
    fn every_listing_is_as_on_macos() {
        assert_eq!(compare(&[LISTS]), (247, NAMES_UNMEASURED, Vec::new()));
    }

    /// 四つの時刻は macOS と同じ。
    #[test]
    fn every_time_is_as_on_macos() {
        assert_eq!(compare(&[TIMES]), (1730, 0, Vec::new()));
    }

    /// ファイルの取る場所は macOS と同じ。
    #[test]
    fn every_file_takes_room_as_on_macos() {
        assert_eq!(compare(&[SPACE]), (89, 0, Vec::new()));
    }

    /// 列の数と、macOS と違う答え。
    fn compare(suites: &[&str]) -> (usize, usize, Vec<String>) {
        let (mut cases, mut stopped) = (0_usize, 0_usize);
        let mut wrong = Vec::new();
        for suite in suites {
            let (mut files, mut case, mut ended, mut ticks, mut calls) = (system(room()), "", false, 0_i64, 0_u32);
            for line in suite.lines() {
                if let Some(name) = line.strip_prefix("case ") {
                    (files, case, ended, ticks, calls) = (system(room()), name, false, 0, 0);
                    cases = cases.checked_add(1).unwrap();
                    continue;
                }
                if ended {
                    continue;
                }
                let (operation, expected) = line.split_once(" = ").unwrap();
                if operation == "tick" {
                    (ticks, calls) = (ticks.saturating_add(1), 0);
                    continue;
                }
                // (本物の時計と同じに、同じ一秒の中でも呼び出しごとに進む)
                calls = calls.saturating_add(1);
                files.set_now(Time { seconds: EPOCH.saturating_add(ticks), nanos: calls });
                let words: Vec<&str> = operation.split_ascii_whitespace().collect();
                let answer = match call(&mut files, &words, EPOCH.saturating_add(ticks)) {
                    Err(Failure::Unmeasured(sake_files::Case::NameBytes)) => {
                        (ended, stopped) = (true, stopped.saturating_add(1));
                        continue;
                    }
                    Ok(answer) => answer,
                    Err(Failure::Refused(refusal)) => format!("errno {}", errno(refusal)),
                    // (知らない fcntl の命令は、置き場所が ENOTTY で断る。番号は OS の層が持つ)
                    Err(Failure::Unmeasured(sake_files::Case::Outside)) if words[0] == "fcntl" => "errno 25".to_owned(),
                    Err(other) => format!("{other:?}"),
                };
                if answer != expected {
                    wrong.push(format!("{case}: {operation}: {answer} (macOS は {expected})"));
                }
                if let Err(broken) = files.audit() {
                    panic!("{case}: {operation} の後: {broken:?}");
                }
            }
        }
        wrong.truncate(20);
        (cases, stopped, wrong)
    }

}
