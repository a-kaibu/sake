//! 記録と再生が論理出力 (画面と音) を比べ、実行器を選べること (レビュー ada52fb7 §4)。
//!
//! - 記録のホスト (`Recorder`) は、画面と音を包んだホストへ渡す前に、その記録の形 (`Event::Frame`・
//!   `Event::Sound`) を記録に足す。
//! - 再生のホスト (`Replayer`) は、画面と音を記録の次のやり取りと比べる (`self.take`)。捨てると、
//!   出力だけが変わった実行を同じとみなす。
//! - 記録と再生 (`trace/`) は実行器を決め打ちしない (`Reference` を名指ししない)。呼び出し側が渡した
//!   実行器で実行し、その識別を見出しに持つ。
//!
//! 検出しないもの: 記録の形が出力の中身を表すこと (それは試験 `sake::trace` が、画素・PCM・時刻を
//! 一つ変えた記録をちょうどその位置で見つけることで確かめる)。

use quote::ToTokens;

use crate::{Repo, Report, Rule};

const RECORDER: &str = "crates/sake/src/trace/recorder.rs";
const REPLAYER: &str = "crates/sake/src/trace/replayer.rs";

/// `path` の、トレイト `trait_name` の実装の関数 `name` の本体 (トークンの列)。
fn body(text: &str, trait_name: &str, name: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    file.items.iter().find_map(|item| {
        let syn::Item::Impl(block) = item else { return None };
        let (_, path, _) = block.trait_.as_ref()?;
        if !path.segments.last().is_some_and(|segment| segment.ident == trait_name) {
            return None;
        }
        block.items.iter().find_map(|item| {
            if let syn::ImplItem::Fn(function) = item
                && function.sig.ident == name
            {
                return Some(function.block.to_token_stream().to_string());
            }
            None
        })
    })
}

/// 記録は出力を記録し、再生は出力を比べ、どちらも実行器を決め打ちしない。
pub fn trace_outputs(repo: &Repo, report: &mut Report) {
    for (trait_name, name, event) in [("Screen", "frame", "Event :: Frame (FrameKey :: of (& frame))"), ("Speaker", "sound", "Event :: Sound (SoundKey :: of (& sound))")] {
        match body(repo.text(RECORDER), trait_name, name) {
            Some(code) if code.contains(&format!("self . events . push ({event})")) => {}
            Some(_) => report.add(RECORDER, 1, format!("記録のホストの {trait_name}::{name} が出力を記録に足していない (出力の違う実行を見つけられない)")),
            None => report.add(RECORDER, 1, format!("記録のホストに {trait_name}::{name} が無い")),
        }
        match body(repo.text(REPLAYER), trait_name, name) {
            Some(code) if code.contains(&format!("let key = {event}")) && code.contains("self . take (") => {}
            Some(_) => report.add(REPLAYER, 1, format!("再生のホストの {trait_name}::{name} が出力を記録と比べていない")),
            None => report.add(REPLAYER, 1, format!("再生のホストに {trait_name}::{name} が無い")),
        }
    }
    for (path, text) in repo.under("crates/sake/src/trace/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("Reference") {
                report.add(path, at.saturating_add(1), "記録と再生が実行器を決め打ちしている (呼び出し側の実行器で実行し、その識別を見出しに持つ)");
            }
        }
    }
}

/// 自己試験: 記録が画面を記録しない。
pub(crate) fn unrecorded_frame(repo: &mut Repo) {
    repo.edit(RECORDER, |text| text.replacen("        self.events.push(Event::Frame(FrameKey::of(&frame)));\n", "", 1));
}

/// 自己試験: 再生が音を比べずに捨てる。
pub(crate) fn ignored_sound(repo: &mut Repo) {
    repo.edit(REPLAYER, |text| text.replacen("        self.take(|| format!(\"{key:?}\"), |event| *event == key);\n    }\n}\n\nimpl Console", "        drop(key);\n    }\n}\n\nimpl Console", 1));
}

/// 自己試験: 記録が参照実行器で実行する。
pub(crate) fn fixed_executor(repo: &mut Repo) {
    repo.edit("crates/sake/src/trace/mod.rs", |text| text.replacen("let outcome = run_program(&mut recorder, &mut *executor, program, options);", "let outcome = run_program(&mut recorder, &mut crate::run::Reference, program, options);", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trace-outputs",
    kind: crate::Kind::Pin,
    about: "記録は画面と音を記録し、再生はそれを比べ、どちらも実行器を決め打ちしない",
    check: trace_outputs,
    breaks: &[unrecorded_frame, ignored_sound, fixed_executor],
};
