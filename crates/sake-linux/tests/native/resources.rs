//! プロセスの資源の上限 (CPU の時間と、利用者ごとのプロセスの数)。

use sake_core::exec::Reference;
use sake_linux::machine::I386;
use sake_linux::stack::Identity;
use sake_testkit::linux;

use super::on_sake::{Start, jit, on, reading};
use super::real::Tried;
use super::{ENVIRONMENT, place};

/// CPU の時間を使い切るまで回すので、命令の数を区切らず、翻訳した実行器だけで比べる。
#[test]
fn cpu_time_is_limited_like_linux() -> Tried<()> {
    let process = place(linux::PROCESS)?;
    let arguments = ["cpu_limits"];
    let (wanted, identity) = process.native(&arguments, &[])?;
    let start = Start { path: &process.path, exe: &process.exe, arguments: &arguments, environment: &ENVIRONMENT, identity, input: &[], libraries: &[] };
    let seen = on(I386::new(&mut jit()?), &start, reading()?, u64::MAX)?;
    assert_eq!(seen, wanted);
    Ok(())
}

/// 特権のあるプロセスが利用者を替える場面は、比べる側が root とは限らないので、root の本物の Linux の出力を持つ。
#[test]
fn a_new_user_is_limited_like_linux() -> Tried<()> {
    const WANTED: &str = "become 0\nalone at one -11\nalone at none -11\nwaited 1\nstatus 0\nbecome 0\nexec -11\nraise 0\nraised 0\nwaited 1\nstatus 0\nwaited 1\nstatus 0\nwaited 1\nstatus 9\nwaited 1\nstatus 9\nbeside a zombie -11\nwaited 1\nstatus 0\nafter reaping 0\nwaited 1\nstatus 0\nwaited 1\nstatus 0\n";
    let identity = Identity { user: 0, group: 0, process: 100, parent: 99, process_group: 100, session: 99 };
    let seen = place(linux::PROCESS)?.sake(Reference, identity, &["process_counts_as_root"], &[])?;
    assert_eq!(seen.out, WANTED);
    Ok(())
}
