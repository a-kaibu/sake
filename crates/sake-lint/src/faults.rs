//! メモリの失敗の報せ方を実機に合わせる (guest/addr16.golden で Windows 実機と比べる)。
//!
//! - 読んで書き戻す命令 (ADD [m]・INC・XCHG・BTS など) の読み出しの失敗は、実機では書き込みの失敗
//!   (EXCEPTION_RECORD の ExceptionInformation[0] が 1)。参照実行器・翻訳した実行・SSA の評価のすべてが
//!   `MemFault::reported_for` を通す。片方だけだと、実行の形でゲストの見る例外が変わる。
//! - CMPS は ES:[EDI] を先に読む (両方が読めないとき、実機は EDI の番地で失敗する)。

use crate::{Repo, Report, Rule};

const EXEC: &str = "crates/sake-cpu/src/exec.rs";
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
const EVAL: &str = "crates/sake-ssa/src/eval.rs";
const STRING: &str = "crates/sake-cpu/src/exec/ops.rs";
const EMIT_STRING: &str = "crates/sake-wasm/src/emit/ops/string.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 5] = [
    (EXEC, "        Exit::Fault(fault) => Exit::Fault(fault.reported_for(inst.op)),", "参照実行器が、読んで書き戻す命令の読み出しの失敗を読み出しとして報せる"),
    (DISPATCH, "                    let fault = fetch_decode(bus, cpu.eip).map_or(fault, |inst| fault.reported_for(inst.op));", "翻訳した実行が、読んで書き戻す命令の読み出しの失敗を読み出しとして報せる"),
    (EVAL, "                    let fault = fetch_decode(bus, now.eip).map_or(fault, |inst| fault.reported_for(inst.op));", "SSA の評価が、読んで書き戻す命令の読み出しの失敗を読み出しとして報せる"),
    (STRING, "                let b = self.load(width, edi)?;\n                let a = self.load(width, source)?;", "参照実行器の CMPS が ESI の側を先に読み、実機と違う番地で失敗する"),
    (EMIT_STRING, "                let b = e.load(width, edi, eip);\n                (e.load(width, source, eip), b)", "翻訳した CMPS が ESI の側を先に読み、実機と違う番地で失敗する"),
];

/// 失敗の報せ方を実機に合わせる。
pub fn fault_access(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験: 参照実行器が読み出しのまま報せる。
fn exec_as_read(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["Exit::Fault(fault) => Exit::Fault(", "fault.reported_for(inst.op)),"].concat(), "Exit::Fault(fault) => Exit::Fault(fault),"));
}

/// 自己試験: 翻訳した実行が読み出しのまま報せる。
fn dispatch_as_read(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["map_or(fault, |inst| ", "fault.reported_for(inst.op));"].concat(), "map_or(fault, |_| fault);"));
}

/// 自己試験: SSA の評価が読み出しのまま報せる。
fn eval_as_read(repo: &mut Repo) {
    repo.edit(EVAL, |text| text.replace(&["map_or(fault, |inst| ", "fault.reported_for(inst.op));"].concat(), "map_or(fault, |_| fault);"));
}

/// 自己試験: 参照実行器の CMPS が ESI の側を先に読む。
fn exec_source_first(repo: &mut Repo) {
    repo.edit(STRING, |text| text.replace(&["let b = self.load(width, edi)?;\n", "                let a = self.load(width, source)?;"].concat(), "let a = self.load(width, source)?;\n                let b = self.load(width, edi)?;"));
}

/// 自己試験: 翻訳した CMPS が ESI の側を先に読む。
fn emit_source_first(repo: &mut Repo) {
    repo.edit(EMIT_STRING, |text| text.replace(&["let b = e.load(width, edi, eip);\n", "                (e.load(width, source, eip), b)"].concat(), "let a = e.load(width, source, eip);\n                (a, e.load(width, edi, eip))"));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 5] = [exec_as_read, dispatch_as_read, eval_as_read, exec_source_first, emit_source_first];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "fault-access",
    about: "読んで書き戻す命令の読み出しの失敗は参照実行器・翻訳・SSA 評価のすべてで書き込みの失敗として報せ、CMPS は ES:[EDI] を先に読む (Windows 実機と同じ)",
    check: fault_access,
    breaks: &BREAKS,
};
