//! 縦断シナリオのゲストを偽のホストで動かし、Windows 実機の出力と比べる (tls.rs・critsec.rs・dll.rs が使う)。

use sake::end::End;
use sake::host::fake::{Behavior, FakeHost};
use sake::run::{Options, Program, Reference, run_program};

/// `program` の終わり方が終了コード `exit`、標準出力が `golden` で、資源と標準エラーが残らない。
pub fn matches_windows<'p>(program: impl Into<Program<'p>>, golden: &[u8], exit: u32, behavior: Behavior) -> Result<(), String> {
    let mut host = FakeHost::new(behavior);
    let outcome = run_program(&mut host, &mut Reference, program.into(), Options::default());
    if outcome.end != (End::Exited { code: exit, exception: None }) {
        return Err(format!("終わり方 {:?}", outcome.end));
    }
    let (got, want) = (String::from_utf8_lossy(host.stdout()), String::from_utf8_lossy(golden));
    if got != want {
        return Err(format!("標準出力が違う:\n{got}"));
    }
    if host.open_files() != 0 || !host.stderr().is_empty() {
        return Err("資源か標準エラーが残った".to_owned());
    }
    Ok(())
}
