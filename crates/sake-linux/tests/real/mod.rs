//! この機械の Linux の上で実行ファイルを動かす道具 (tests/native/main.rs・tests/files/main.rs・tests/arm64.rs が使う)。

use std::io::Write as _;
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};

use sake_linux::stack::Identity;

/// 試験の道具の結果 (失敗は試験が見せる)。
pub(crate) type Tried<T> = Result<T, Box<dyn std::error::Error>>;

/// 終わり方。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Exited(i32),
    Signaled(i32),
    Other(String),
}

/// 動かした結果。
pub(crate) struct Ended {
    pub(crate) end: Finish,
    pub(crate) out: Vec<u8>,
    pub(crate) err: Vec<u8>,
    /// 動かしたプロセスの識別。
    pub(crate) identity: Identity,
}

/// 機械ごとに違う上限を揃える。記述子の数は Linux の既定の 1024。スタックは Linux の既定で sake の値でもある 8 MiB (GitHub の機械は 16 MiB)。
/// コアの上限 1 は、ファイルにもパイプの先の道具にもコアを渡さない、Linux が決めた値 (core(5))。
pub(crate) const LIMITS: [&str; 3] = ["--stack=8388608:", "--core=1:", "--nofile=1024:"];

/// `nobody` の使う人とグループの番号。
pub(crate) const NOBODY: u32 = 65534;

/// 本物を動かす使う人とグループ。sake の始めのプロセスは root でないので、試験を root で動かすときは nobody にして比べる。
pub(crate) fn owner() -> Tried<(u32, u32)> {
    let own = std::fs::metadata("/proc/self")?;
    Ok(if own.uid() == 0 { (NOBODY, NOBODY) } else { (own.uid(), own.gid()) })
}

/// 使う人とグループ `owner` で走る命令 `command` を、環境 `environment`、標準入力 `input` で終わりまで動かす。
pub(crate) fn watch(mut command: Command, owner: (u32, u32), environment: &[(&str, &str)], input: &[u8]) -> Tried<Ended> {
    let mut child = command
        .env_clear()
        .envs(environment.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // (子はこのプロセスのグループとセッションを引き継ぐ)
    let stat = std::fs::read_to_string("/proc/self/stat")?;
    // (名前の欄は空白を含みうるので、閉じ括弧の後ろから数える: 状態・親・グループ・セッション)
    let fields: Vec<&str> = stat.rsplit(')').next().ok_or("stat の形が違う")?.split_whitespace().collect();
    let [_, _, group, session, ..] = fields[..] else { return Err("stat の欄が足りない".into()) };
    let identity = Identity { user: owner.0, group: owner.1, process: child.id(), parent: std::process::id(), process_group: group.parse()?, session: session.parse()? };
    let mut stdin = child.stdin.take().ok_or("標準入力が無い")?;
    let output = std::thread::scope(|scope| {
        // 読まずに終わるゲストもあるので、書けなくてもよい。
        scope.spawn(move || drop(stdin.write_all(input)));
        child.wait_with_output()
    })?;
    let end = match (output.status.code(), output.status.signal()) {
        (Some(code), _) => Finish::Exited(code),
        (None, Some(signal)) => Finish::Signaled(signal),
        (None, None) => Finish::Other(output.status.to_string()),
    };
    Ok(Ended { end, out: output.stdout, err: output.stderr, identity })
}
