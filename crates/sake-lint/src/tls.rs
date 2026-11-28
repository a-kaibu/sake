//! 実行ファイルの TLS の約束。
//!
//! __declspec(thread) の変数はスレッドごとの領域 (スレッド環境の FS:[0x2C] の表が指す) にあり、C の
//! 実行時ライブラリは TLS の関数でスレッドの初めと終わりを知る (MinGW の実行時ライブラリは、ここで
//! スレッドごとの鍵の後始末をする)。どれかのスレッドで領域を置かないか関数を呼ばないと、そのスレッドの
//! 変数が別のスレッドの値になるか、後始末が走らない。

use crate::{Repo, Report, Rule};

const THREADS: &str = "crates/sake/src/win/threads.rs";
const CALLS: &str = "crates/sake/src/win/calls.rs";
const API: &str = "crates/sake/src/win/api.rs";
const MOD: &str = "crates/sake/src/win/mod.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 6] = [
    (THREADS, "Some(dir) => match self.thread_tls(env, dir, teb, start, esp, reason)? {", "作るスレッドに TLS の領域を置かず、ATTACH で知らせない"),
    (THREADS, "mem.write_u32(teb.wrapping_add(TEB_TLS_POINTER), table.get())?;", "スレッド環境が TLS の表を指さない (変数のアクセスが別の所を読む)"),
    (CALLS, "let reply = self.tls_detach(env, thread, TlsReason::ThreadDetach, 0, code)?;", "開始関数から戻ったスレッドを DLL_THREAD_DETACH で知らせずに終わらせる"),
    (CALLS, "if self.threads.get(&thread).is_some_and(|entry| entry.id == MAIN_THREAD_ID) {", "入口から戻った最初のスレッドを、ExitProcess と同じに終わらせない"),
    (API, "win.exit_process(env, at.thread, code)", "ExitProcess が DLL_PROCESS_DETACH で知らせずに終わる"),
    (MOD, "win.spawn(env, start, peb.get(), win.default_stack, TlsReason::ProcessAttach)?", "最初のスレッドを DLL_PROCESS_ATTACH で知らせない"),
];

/// TLS の領域と関数の知らせが、どのスレッドの作成と終わりにもある。
pub fn tls_notified(repo: &Repo, report: &mut Report) {
    for (path, keep, why) in KEEPS {
        if !repo.text(path).contains(keep) {
            report.add(path, 1, format!("`{keep}` が無い: {why}"));
        }
    }
    // スレッドを終わらせるのは、TLS の後始末の後 (tls_detach) か TLS の無いときだけ。
    let calls = repo.text(CALLS);
    let returned = calls.find("GateTarget::ThreadReturn => {").and_then(|start| calls.get(start..)).and_then(|rest| rest.find("GateTarget::CallbackReturn").and_then(|end| rest.get(..end)));
    if let Some(body) = returned
        && body.matches("env.kernel.terminate_thread(").count() != 1
    {
        report.add(CALLS, 1, "開始関数から戻ったスレッドを、TLS の無いとき以外にも直に終わらせている");
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [no_thread_tls, no_detach, direct_exit];

/// 自己試験: 作るスレッドに TLS を置かない。
fn no_thread_tls(repo: &mut Repo) {
    repo.edit(THREADS, |text| text.replace(&["Some(dir) => match self.thread_tls(env, dir, teb, start, esp, ", "reason)? {"].concat(), "Some(dir) => match Ok::<_, Resource>((None, start, esp)) {"));
}

/// 自己試験: 戻ったスレッドを DETACH で知らせない。
fn no_detach(repo: &mut Repo) {
    repo.edit(CALLS, |text| text.replace(&["let reply = self.tls_detach(env, thread, TlsReason::Thread", "Detach, 0, code)?;"].concat(), "let reply = Reply::Ended;"));
}

/// 自己試験: ExitProcess がその場で終わる。
fn direct_exit(repo: &mut Repo) {
    repo.edit(API, |text| text.replace(&["win.exit_process(env, at.thread, ", "code)"].concat(), "{ env.kernel.exit_process(win.process, kome::ExitCode::new(u64::from(code)))?; Ok(Reply::Ended) }"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "tls-notified",
    about: "実行ファイルの TLS は、どのスレッドも作るときに置いて DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH で知らせ、終わるときに DETACH で知らせる",
    check: tls_notified,
    breaks: &BREAKS,
};
