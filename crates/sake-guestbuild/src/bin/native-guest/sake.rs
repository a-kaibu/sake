//! sake でゲストを走らせ、記録と比べる。

use super::*;

/// `command` を、標準入力に `stdin` を渡し、出力を `target/<名前>.txt` と `.err` に書かせて動かす。
pub(super) fn run(mut command: Command, stdin: Stdio, text: Option<&str>, name: &str) -> Result<Option<u32>, String> {
    let (stdout, stderr) = (Path::new(OUTPUTS).join(format!("{name}.txt")), Path::new(OUTPUTS).join(format!("{name}.err")));
    command.stdin(stdin).stdout(File::create(&stdout).map_err(at(&stdout))?).stderr(File::create(&stderr).map_err(at(&stderr))?);
    let failed = |error: std::io::Error| format!("{name}: 動かせない: {error}");
    let mut child = command.spawn().map_err(failed)?;
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), text) {
        pipe.write_all(text.as_bytes()).map_err(failed)?;
    }
    let id = child.id().to_string();
    let (sender, receiver) = mpsc::channel();
    // 待つ間に時計の割り込みを変えないように、期限はこのスレッドの一度の待ちで見る。
    let waiter = thread::spawn(move || sender.send(child.wait()));
    let status = receiver.recv_timeout(LIMIT);
    if status.is_err() {
        let (program, arguments): (&str, &[&str]) = if cfg!(windows) { ("taskkill", &["/F", "/T", "/PID", &id]) } else { ("kill", &["-9", &id]) };
        Command::new(program).args(arguments).stdout(Stdio::null()).status().map_err(failed)?;
    }
    waiter.join().map_err(|_| format!("{name}: 終わりを待つスレッドが止まった"))?.unwrap_or_default();
    let code = match status {
        Ok(status) => status.map_err(failed)?.code().map(|code| u32::from_ne_bytes(code.to_ne_bytes())),
        Err(_) => None,
    };
    Ok(code)
}

/// 照合をする親だけが、子の残した出力を読む。
pub(super) fn output(name: &str, code: Option<u32>) -> Result<Ran, String> {
    let read = |kind| {
        let file = Path::new(OUTPUTS).join(format!("{name}.{kind}"));
        fs::read(&file).map_err(at(&file))
    };
    Ok(Ran { code, stdout: read("txt")?, stderr: read("err")? })
}

/// `dir` の中のゲストの実行ファイルの絶対の道筋。
pub(super) fn placed(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let exe = dir.join(file);
    std::path::absolute(&exe).map_err(at(&exe))
}

/// ゲストを sake の実ホストで動かす。機械のフォントは Windows 実機の C:\Windows\Fonts と同じファイル。書体の一覧は、比べる記録と同じく
/// 実機で測った全て。
fn on_sake(dir: &Path, guest: &Guest) -> Result<Ran, String> {
    let mut command = Command::new("target/release/sake");
    command.arg("run").arg(placed(dir, &guest.file_name())?).args(["--fonts", "target/fonts", "--measured-font-list", "--codepage", &guest.codepage.to_string()]);
    if guest.undrawn_menus {
        command.arg("--undrawn-menus");
    }
    if guest.compat {
        command.arg("--opengl-driver");
    }
    if let Some(text) = &guest.stdin {
        let path = dir.join(format!("{}.stdin", guest.name));
        fs::write(&path, text).map_err(at(&path))?;
        command.arg("--stdin").arg(path);
    }
    if !guest.arguments.is_empty() {
        command.arg("--").args(&guest.arguments);
    }
    let name = format!("sake-{}", guest.name);
    output(&name, run(command, Stdio::null(), None, &name)?)
}

/// この機械の記録を作る差分 (測っていなければ元の記録)。
pub(super) fn changes(machine: Machine, guest: &Guest) -> Result<Option<String>, String> {
    let changes = Path::new(SOURCES).join("windows-2025").join(format!("{}.diff", guest.name));
    if machine == Machine::Windows2025 && changes.is_file() {
        Ok(Some(fs::read_to_string(&changes).map_err(at(&changes))?))
    } else {
        Ok(None)
    }
}

/// 標準出力が記録に合うか。sake の実ホストは、一覧 (guest/<名前>.apart) の画素の差 1 を試験の照合と同じく許す。
pub(super) fn stdout_matches(machine: Machine, guest: &Guest, golden: &[u8], got: &[u8]) -> Result<bool, String> {
    if machine == Machine::Sake && let Some(list) = apart::listed(Path::new(SOURCES), &guest.name)? {
        return check::apart_matches(guest, golden, got, &list);
    }
    check::stdout_matches(guest, golden, got, changes(machine, guest)?.as_deref())
}

/// `sake`。C:\ は実行ファイルのディレクトリなので、並べて動かすゲストが互いのファイルを見ないように、組ごとに自分の写しで動かす。時間を測るゲストは、
/// 他の組が CPU を使い終わってから一つずつ動かす。
pub(super) fn sake(names: &[&str]) -> Result<bool, String> {
    let workshop = Workshop::open()?;
    let run = workshop.build(Path::new(PLACE), &workshop.chosen(names)?, Before::Nothing)?;
    let run: Vec<&Guest> = run.into_iter().filter(|guest| !guest.measured_only).collect();
    let (alone, together): (Vec<&Guest>, Vec<&Guest>) = run.into_iter().partition(|guest| guest.timed);
    let worker = |number: usize, guests: &[&Guest]| -> Result<bool, String> {
        let dir = PathBuf::from(format!("{PLACE}-{number}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(at(&dir))?;
        }
        fs::create_dir_all(&dir).map_err(at(&dir))?;
        for (_, name) in BESIDE {
            put(PLACE, name, &dir, name)?;
        }
        for guest in guests {
            put(PLACE, &guest.file_name(), &dir, &guest.file_name())?;
        }
        let mut fine = true;
        for guest in guests {
            fine &= check(Machine::Sake, guest, &on_sake(&dir, guest)?)?;
        }
        Ok(fine)
    };
    let fine = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|number| {
                let mine: Vec<&Guest> = together.iter().copied().skip(number).step_by(WORKERS).collect();
                scope.spawn(move || worker(number, &mine))
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().map_err(|_| "組のスレッドが止まった".to_owned())?).collect::<Result<Vec<bool>, String>>()
    })?;
    Ok(worker(0, &alone)? && fine.into_iter().all(|fine| fine))
}
