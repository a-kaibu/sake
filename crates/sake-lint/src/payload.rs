//! 書き込みの内容を写すのは要求を出すときの一度だけ (レビュー ada52fb7 §2)。
//!
//! `Payload` は要求の時点のゲストのメモリの写しで、短い転送の続きとホストへ渡す写しはバッファを共有する。
//! 新しいバッファを作る `Payload::new` を呼んでよいのは、ゲストのメモリから内容を読んで要求を作る所
//! (`win/kernel32/file.rs`) と、記録から要求を読み直す所 (`trace/text.rs`) だけ。続きを作る所で `Payload::new` を
//! 呼ぶと、続きごとに残りを写す (O(N²/c)) 形に戻る。
//!
//! 写した量そのものは試験 `sake::copies` が確保のバイト数で確かめる (ここでは呼ぶ場所だけを見る)。

use crate::{Repo, Report, Rule};

/// `Payload::new` を呼んでよいファイル。
const ALLOWED: [&str; 2] = ["crates/sake/src/win/kernel32/file.rs", "crates/sake/src/trace/text.rs"];

/// `Payload::new` は要求を作る所と記録を読む所だけで呼ぶ。
pub fn payload_once(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if ALLOWED.contains(&path) {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("Payload::new(") {
                report.add(path, at.saturating_add(1), "書き込みの内容のバッファを新しく作っている (要求を作る win/kernel32/file.rs の外では、続きもホストへの写しもバッファを共有する)");
            }
        }
    }
}

/// 自己試験: 続きを作るときに残りを新しいバッファへ写す。
pub(crate) fn copied_continuation(repo: &mut Repo) {
    repo.edit("crates/sake/src/host/mod.rs", |text| text.replacen("                data: data.skip(usize::try_from(done).ok()?)?,", "                data: Payload::new(data.bytes().get(usize::try_from(done).ok()?..)?.to_vec()),", 1));
}

/// 自己試験: ホストへ渡す前に内容を写し直す。
pub(crate) fn copied_submit(repo: &mut Repo) {
    repo.edit("crates/sake/src/run/io.rs", |text| text.replacen("                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);", "                let transfer = match transfer { crate::host::Transfer::Write { file, offset, data } => crate::host::Transfer::Write { file, offset, data: crate::host::Payload::new(data.bytes().to_vec()) }, read @ crate::host::Transfer::Read { .. } => read };\n                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "payload-once",
    kind: crate::Kind::Structure,
    about: "書き込みの内容のバッファ (Payload::new) を作るのは要求を作る所と記録を読む所だけ (続きとホストへの写しはバッファを共有する)",
    check: payload_once,
    breaks: &[copied_continuation, copied_submit],
};
