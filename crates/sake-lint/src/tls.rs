//! DLL と実行ファイルの TLS の知らせの約束。
//!
//! __declspec(thread) の変数はスレッドごとの領域 (スレッド環境の FS:[0x2C] の表が指す) にあり、DLL と
//! C の実行時ライブラリは、初期化の関数 (DllMain) と TLS の関数でスレッドとプロセスの初めと終わりを
//! 知る (MinGW の実行時ライブラリは、ここでスレッドごとの鍵の後始末をする)。どれかのスレッドで領域を
//! 置かないか知らせないと、そのスレッドの変数が別のスレッドの値になるか、初期化や後始末が走らない。
//! 知らせる順は、初めは DLL の初期化の順の後に実行ファイルの TLS、終わりは DLL の逆の順の後に TLS。

use crate::{Repo, Report, Rule};

const THREADS: &str = "crates/sake/src/win/threads.rs";
const CALLS: &str = "crates/sake/src/win/calls.rs";
const API: &str = "crates/sake/src/win/api.rs";
const MOD: &str = "crates/sake/src/win/mod.rs";
const MODULES: &str = "crates/sake/src/win/modules.rs";
const THREADING: &str = "crates/sake/src/win/threading.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 14] = [
    (THREADS, "Some(dir) => match self.thread_tls(env, dir, teb)? {", "作るスレッドに TLS の領域を置かない"),
    (THREADS, "mem.write_u32(teb.wrapping_add(TEB_TLS_POINTER), table.get())", "スレッド環境が TLS の表を指さない (変数のアクセスが別の所を読む)"),
    (THREADS, "(self.attach_gate(), Some((start.get(), reason)))", "知らせる関数があるのに、スレッドが開始関数から直に始まる"),
    (CALLS, "let reply = self.notify(env, thread, reason, 0, After::Start)?;", "スレッドの初めに DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH で知らせない"),
    (CALLS, "let reply = self.end_thread(env, thread, code)?;", "開始関数から戻ったスレッドを end_thread で終えない (DLL_THREAD_DETACH で知らせずに終わらせる)"),
    (THREADS, "self.notify(env, thread, TlsReason::ThreadDetach, 0, After::Exit(code))", "終えるスレッドを DLL_THREAD_DETACH で知らせずに終わらせる"),
    (THREADING, "win.end_thread(env, at.thread, code)", "ExitThread が DLL_THREAD_DETACH で知らせずに終わる"),
    (THREADING, "return win.exit_process(env, at.thread, code);", "最後のスレッドの ExitThread がプロセスを DLL_PROCESS_DETACH で知らせて終えない"),
    (CALLS, "if self.threads.get(&thread).is_some_and(|entry| entry.id == MAIN_THREAD_ID) {", "入口から戻った最初のスレッドを、ExitProcess と同じに終わらせない"),
    (API, "win.exit_process(env, at.thread, code)", "ExitProcess が DLL_PROCESS_DETACH で知らせずに終わる"),
    (MOD, "win.spawn(env, start, peb.get(), stack, TlsReason::ProcessAttach, Start::Ready)?", "最初のスレッドを DLL_PROCESS_ATTACH で知らせない"),
    (MODULES, "TlsReason::ProcessAttach | TlsReason::ThreadAttach => dlls.into_iter().chain(tls).collect(),", "初めの知らせが DLL の初期化の順でない"),
    (MODULES, "TlsReason::ProcessDetach | TlsReason::ThreadDetach => dlls.into_iter().rev().chain(tls).collect(),", "終わりの知らせが、DLL の逆の順の後に TLS の関数の順 (Windows 実機) でない"),
    (THREADS, "return Err(End::Unsupported(Unsupported::DllInit(name.to_owned())));", "プロセスの初めに FALSE を返した DLL を見過ごす"),
];

/// TLS の領域と関数の知らせが、どのスレッドの作成と終わりにもある。
pub fn tls_notified(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    // スレッドを終わらせるのは end_thread の中の、知らせる関数の無いときだけ。開始関数から戻ったときは
    // end_thread を通す。
    let calls = repo.text(CALLS);
    let returned = calls.find("GateTarget::ThreadReturn => {").and_then(|start| calls.get(start..)).and_then(|rest| rest.find("GateTarget::CallbackReturn").and_then(|end| rest.get(..end)));
    if let Some(body) = returned
        && body.contains("env.kernel.terminate_thread(")
    {
        report.add(CALLS, 1, "開始関数から戻ったスレッドを、end_thread を通さずに直に終わらせている");
    }
    let threads = repo.text(THREADS);
    let ending = threads.find("fn end_thread(").and_then(|start| threads.get(start..)).and_then(|rest| rest.find("\n    }").and_then(|end| rest.get(..end)));
    if ending.is_none_or(|body| body.matches("env.kernel.terminate_thread(").count() != 1) {
        report.add(THREADS, 1, "end_thread が、知らせる関数の無いとき以外にも直にスレッドを終わらせている");
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 6] = [no_thread_tls, no_detach, direct_exit, no_attach, exit_thread_skips_detach, return_terminates];

/// 自己試験: 作るスレッドに TLS を置かない。
fn no_thread_tls(repo: &mut Repo) {
    repo.edit(THREADS, |text| {
        text.replace(&["Some(dir) => match self.thread_tls(env, dir, ", "teb)? {"].concat(), "Some(_) => match Ok::<(Va, u32), Resource>((teb, 0)) {")
            .replacen("                Ok(block) => Some(block),", "                Ok(_) => None,", 1)
    });
}

/// 自己試験: 終えるスレッドを DETACH で知らせない。
fn no_detach(repo: &mut Repo) {
    repo.edit(THREADS, |text| text.replace(&["self.notify(env, thread, TlsReason::Thread", "Detach, 0, After::Exit(code))"].concat(), "Ok(Reply::Ended)"));
}

/// 自己試験: ExitThread がその場で終わる。
fn exit_thread_skips_detach(repo: &mut Repo) {
    repo.edit(THREADING, |text| text.replace(&["win.end_thread(env, at.", "thread, code)"].concat(), "{ env.kernel.terminate_thread(at.thread, kome::ExitCode::new(u64::from(code)))?; Ok(Reply::Ended) }"));
}

/// 自己試験: 開始関数から戻ったスレッドを直に終わらせる。
fn return_terminates(repo: &mut Repo) {
    repo.edit(CALLS, |text| text.replace(&["let reply = self.end_thread(env, ", "thread, code)?;"].concat(), "env.kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?; let reply = Reply::Ended;"));
}

/// 自己試験: ExitProcess がその場で終わる。
fn direct_exit(repo: &mut Repo) {
    repo.edit(API, |text| text.replace(&["win.exit_process(env, at.thread, ", "code)"].concat(), "{ env.kernel.exit_process(win.process, kome::ExitCode::new(u64::from(code)))?; Ok(Reply::Ended) }"));
}

/// 自己試験: スレッドの初めに知らせない。
fn no_attach(repo: &mut Repo) {
    repo.edit(CALLS, |text| text.replace(&["let reply = self.notify(env, thread, reason, 0, ", "After::Start)?;"].concat(), "let reply = Reply::Return(0);"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "tls-notified",
    about: "実行ファイルの TLS はどのスレッドにも置き、DLL の初期化の関数と TLS の関数は、スレッドを作るときに DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH (DLL の初期化の順、TLS は後) で、終わるときに DETACH (DLL は逆の順、TLS はやはり後) で知らせる",
    check: tls_notified,
    breaks: &BREAKS,
};
