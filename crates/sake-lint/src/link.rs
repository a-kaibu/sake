//! ブロックのつなぎ (Next で抜けたブロックが、ホストへ返らずに次のブロックへ末尾呼び出しで移る) の約束。
//!
//! つないで移った後は、ホストが見るのは入口のブロックだけである。そこで、書き込みは状態の記憶の
//! RUNNING (走っているブロックの先頭) で照らし、書き込みが見張った頁 (つないだブロックの頁) に
//! 届いたらその場で全てのつなぎを外す。どれかが欠けると、書き換えた命令の古い翻訳へ移る。

use crate::{Repo, Report};
use crate::jit::{DISPATCH, starts_fn};

const WASMI: &str = "crates/sake-wasmi/src/lib.rs";
const NODE_ENGINE: &str = "crates/sake-node/src/engine.rs";
const ADAPTER: &str = "crates/sake-wasm/src/adapter.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 8] = [
    (WASMI, "let running = if running == code.span.start { code } else { chain.running(running).ok_or(Failure::State)? };", "wasmi の実行器が、つないで移ったブロックの書き込みを入口のブロックに照らす (RUNNING を引く)"),
    (WASMI, "if bus.watched_writes() != watched {", "wasmi の実行器が、つないだブロックの頁への書き込みでつなぎを外さない"),
    (NODE_ENGINE, "let Some(code) = (if load { Some(lent.code) } else { running(lent, running_at) }) else { return -1 };", "V8 の実行器が、つないで移ったブロックの書き込みを入口のブロックに照らす"),
    (NODE_ENGINE, "if bus.watched_writes() != watched {", "V8 の実行器が、つないだブロックの頁への書き込みでつなぎを外さない"),
    (ADAPTER, "body.instruction(&Instruction::I32Load(crate::emit::at(RUNNING, 2)));", "受け口が書き込みに RUNNING を渡さない"),
    (crate::node::SAKE_MJS, "exports.sake_jit_memory(load ? 1 : 0, addr, len, running)", "JavaScript が長い書き込みに RUNNING を渡さない"),
    (DISPATCH, "        self.unlink::<B>();\n        bus.unwatch();\n", "実行の始まりでつなぎと見張りを外さない (実行の合間のホストの書き込み・変わった境界を見ない)"),
    (DISPATCH, "if matches!(entry.tier, Tier::Baseline(_)) {", "走った回数を数えている baseline のブロックをつなぐ (つないで移ると数えない)"),
];

/// つないで移ったブロックの書き込みは走っているブロックに照らし、見張った頁を書いたら外す。置き場から
/// module を返す関数は、返す前につなぎを外す (外した module へ表から移らない)。
pub fn jit_link(repo: &Repo, report: &mut Report) {
    for (path, keep, why) in KEEPS {
        if !repo.text(path).contains(keep) {
            report.add(path, 1, format!("`{keep}` が無い: {why}"));
        }
    }
    let text = repo.text(DISPATCH);
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = lines.iter().enumerate().filter(|(_, line)| starts_fn(line)).map(|(at, _)| at).collect();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index.saturating_add(1)).copied().unwrap_or(lines.len());
        let Some(body) = lines.get(*start..end) else { continue };
        // 置き場に置く前の module (`module`) は表に無いので、外さずに返してよい。
        let releases = body.iter().position(|line| line.contains("self.engine.release(") && !line.contains("self.engine.release(module);"));
        let unlinks = body.iter().position(|line| line.contains("self.unlink::<B>();"));
        if let Some(release) = releases
            && !unlinks.is_some_and(|unlink| unlink < release)
        {
            report.add(DISPATCH, start.saturating_add(release).saturating_add(1), "module を実行器へ返す前に self.unlink::<B>() でつなぎを外していない");
        }
    }
}

/// 自己試験: wasmi の実行器が書き込みを入口のブロックに照らす。
pub(crate) fn entry_only(repo: &mut Repo) {
    repo.edit(WASMI, |text| text.replace(&["let running = if running == code.span.start { code } else { chain.running(running)", ".ok_or(Failure::State)? };"].concat(), "let running = code;"));
}

/// 自己試験: V8 の実行器が見張った頁への書き込みでつなぎを外さない。
pub(crate) fn kept_links(repo: &mut Repo) {
    repo.edit(NODE_ENGINE, |text| text.replace(&["if bus.watched_writes() ", "!= watched {"].concat(), "if false {"));
}

/// 自己試験: 受け口が RUNNING を渡さない。
pub(crate) fn no_running(repo: &mut Repo) {
    repo.edit(ADAPTER, |text| text.replace(&["body.instruction(&Instruction::I32Load(crate::emit::at(RUN", "NING, 2)));"].concat(), "body.instruction(&Instruction::I32Const(0));"));
}

/// 自己試験: 実行の始まりでつなぎを外さない。
pub(crate) fn linked_across_runs(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["        self.unlink::<B>();\n        bus.unw", "atch();\n"].concat(), "        bus.unwatch();\n"));
}

/// 自己試験: 置き場から外した module を、つないだまま返す。
pub(crate) fn release_linked(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replacen(&["        self.unlink::<B>", "();\n        if let Some(entry) = self.blocks.remove(&start) {"].concat(), "        if let Some(entry) = self.blocks.remove(&start) {", 1));
}
