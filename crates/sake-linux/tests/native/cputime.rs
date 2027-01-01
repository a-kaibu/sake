//! CPU の時間の上限。時間を使い切るまで回すので、命令の数を区切らず、翻訳した実行器だけで比べる。

use sake_linux::machine::I386;
use sake_testkit::linux;

use super::on_sake::{Start, jit, on, reading};
use super::real::Tried;
use super::{ENVIRONMENT, place};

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
