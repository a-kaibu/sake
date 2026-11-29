//! 縦断シナリオのゲストを既定の設定 (既定の ANSI コードページは 932) で動かす (acp.rs・mbcs.rs が使う)。

use sake::end::End;
use sake::host::fake::{Behavior, FakeHost};
use sake::run::{Options, Program, Reference, run_program};

/// `program` を既定の設定 (既定の ANSI コードページは 932) で動かし、終了コード `exit` で終われば
/// 標準出力に `lines` の行が全てあることを確かめる。
pub fn default_settings_print<'p>(program: impl Into<Program<'p>>, exit: u32, lines: &[&str]) -> Result<(), String> {
    let mut host = FakeHost::new(Behavior::default());
    let outcome = run_program(&mut host, &mut Reference, program.into(), Options::default());
    if outcome.end != (End::Exited { code: exit, exception: None }) {
        return Err(format!("終わり方 {:?}", outcome.end));
    }
    let text = String::from_utf8_lossy(host.stdout()).into_owned();
    match lines.iter().find(|want| !text.lines().any(|line| line == **want)) {
        Some(missing) => Err(format!("{missing} の行が無い:\n{text}")),
        None => Ok(()),
    }
}
