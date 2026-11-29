//! 縦断シナリオのゲストを偽のホストで動かし、Windows 実機の出力と比べる (tls.rs・critsec.rs・dll.rs が使う)。
//! 既定の ANSI コードページは CI の Windows 実機と同じ 1252 にする。

use sake::end::End;
use sake::host::fake::{Behavior, FakeHost};
use sake::run::{CodePage, Options, Program, Reference, run_program};

/// `program` の終わり方が終了コード `exit`、標準出力が `golden` で、資源と標準エラーが残らない。
pub fn matches_windows<'p>(program: impl Into<Program<'p>>, golden: &[u8], exit: u32, behavior: Behavior) -> Result<(), String> {
    matches_windows_with_stderr(program, golden, b"", exit, behavior)
}

/// `program` の終わり方が終了コード `exit`、標準出力が `golden`、標準エラーが `stderr` で、資源が残らない。
pub fn matches_windows_with_stderr<'p>(program: impl Into<Program<'p>>, golden: &[u8], stderr: &[u8], exit: u32, behavior: Behavior) -> Result<(), String> {
    let mut host = FakeHost::new(behavior);
    let outcome = run_program(&mut host, &mut Reference, program.into(), Options { code_page: CodePage::Western, ..Options::default() });
    if outcome.end != (End::Exited { code: exit, exception: None }) {
        return Err(format!("終わり方 {:?}", outcome.end));
    }
    let (got, want) = (String::from_utf8_lossy(host.stdout()), String::from_utf8_lossy(golden));
    if got != want {
        return Err(format!("標準出力が違う:\n{got}"));
    }
    if host.stderr() != stderr {
        return Err(format!("標準エラーが違う:\n{}", String::from_utf8_lossy(host.stderr())));
    }
    if host.open_files() != 0 {
        return Err("資源が残った".to_owned());
    }
    Ok(())
}
