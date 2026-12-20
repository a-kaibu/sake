//! V8 の初回呼び出しと、同じバイト列の使い回し: Node のホストがブロックの読み込みの費用を全て数え、
//! 性能のゲートが新しいゲームで初めて訳したブロックの条件で測る約束。
//!
//! V8 は関数を初めて呼ぶときにコンパイルする (遅延コンパイル)。`WebAssembly.Module`・`Instance` の時間には
//! 出ず、最初の `jit_call` やつなぎの呼び出しの中に紛れる。ホストは Instance を作った直後に、TF を立てた
//! 状態でブロックを一度呼び (入口で何もせずに Interpret で返る)、その費用を読み込みに数える。TF の位置や
//! Interpret の番号が Rust と食い違うと、ブロックが命令を実行してしまうか、全ての読み込みが失敗する。
//!
//! V8 は同じプロセスの中で同じバイト列の module の機械語を使い回す。性能のゲートが同じゲストを繰り返すと、
//! 二回目からは Liftoff のコンパイルも遅延コンパイルも起きず、背景で最適化した機械語がすぐ走る
//! (compute で読み込みが 5 分の 1、実行が 3 分の 2 に見えた。docs/measurements.md)。ゲートは
//! `freshBlocks` でバイト列を毎回違えて測る。

use crate::{Repo, Report, Rule};

const SAKE_MJS: &str = crate::node::SAKE_MJS;
const BENCH_MJS: &str = crate::node::BENCH_MJS;
const ABI_RS: &str = "crates/sake-wasm/src/abi.rs";
const STATE_RS: &str = "crates/sake-cpu/src/state.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 8] = [
    (SAKE_MJS, "\nglobalThis[FRESH_SERIAL] ??= { next: 0 };\nconst freshSerial = globalThis[FRESH_SERIAL];\n", "freshBlocks の通し番号をプロセスで一つにしない (作り直した Sake や前後の比較の変更前の sake.mjs が同じバイト列を読み込み、V8 が機械語を使い回す)"),
    (SAKE_MJS, "          this.stateWords[FLAGS / 4] |= TF;\n          const codes = runs.map((run) => run(1n));\n", "読み込んだブロック (まとめた module の全ての関数) を TF を立てて一度呼ばない (V8 の遅延コンパイルが読み込みに数えられず、最初の実行に紛れる)"),
    (SAKE_MJS, "          this.savedState.set(this.stateWords);\n", "初回呼び出しの前の状態の記憶を残さない"),
    (SAKE_MJS, "          this.stateWords.set(this.savedState);\n", "初回呼び出しの後に状態の記憶を書き戻さない"),
    (SAKE_MJS, "          if (codes.some((code) => code !== INTERPRET)) return -1;\n", "初回呼び出しが Interpret で返らなかった (ブロックが命令を実行した) のに読み込みを続ける"),
    (BENCH_MJS, "new Sake(dir, { quiet: true, freshBlocks: true })", "性能のゲートが同じバイト列のブロックを繰り返し読み込み、V8 が使い回した機械語で測る"),
    (BENCH_MJS, "\"instantiate_ms\", \"first_call_ms\"]", "性能のゲートが初回呼び出しの時間を基準と比べない"),
    (BENCH_MJS, "execFileSync(process.execPath, [\"--single-threaded\", new URL(import.meta.url).pathname, \"--ab\"", "前後の比較を V8 の背景のスレッドのある同じプロセスで測る (背景のコンパイル・GC の終わる時機で比が揺れ、変えていない PR が落ちる)"),
];

/// `text` の中の `prefix` に続く文 (`;` まで)。
fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.lines().find_map(|line| line.trim_start().strip_prefix(prefix))?;
    Some(rest.trim_end().trim_end_matches(';').trim())
}

/// `Code::ALL` の並びの中の `Code::Interpret` の位置 (`Code::number` の番号)。
fn interpret_number(abi: &str) -> Option<usize> {
    let list = after(abi, "pub const ALL: [Code; 6] = [")?.trim_end_matches(']');
    list.split(", ").position(|code| code == "Code::Interpret")
}

/// ホストがブロックの初回呼び出しを読み込みの中で済ませ、ゲートが毎回違うバイト列で測る。
pub fn v8_first_call(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    let script = repo.text(SAKE_MJS);
    let abi = repo.text(ABI_RS);
    let pairs = [
        ("const FLAGS = ", after(abi, "pub const FLAGS: u32 = "), ABI_RS, "pub const FLAGS"),
        ("const TF = ", after(repo.text(STATE_RS), "pub const TF: u32 = "), STATE_RS, "Flags::TF"),
    ];
    for (js, rust, path, name) in pairs {
        let left = after(script, js);
        if left.is_none() || left != rust {
            report.add(SAKE_MJS, 1, format!("`{js}` ({left:?}) が {path} の {name} ({rust:?}) と違う"));
        }
    }
    let interpret = interpret_number(abi).map(|at| at.to_string());
    let given = after(script, "const INTERPRET = ").map(str::to_owned);
    if interpret.is_none() || given != interpret {
        report.add(SAKE_MJS, 1, format!("`const INTERPRET = ` ({given:?}) が {ABI_RS} の Code::Interpret の番号 ({interpret:?}) と違う"));
    }
    // 初回呼び出しは、番号を返す (ブロックを置く) 前に済ませる。
    let call = script.find("const codes = runs.map((run) => run(1n));");
    let placed = script.find("this.blocks[index] = run;");
    if call.zip(placed).is_none_or(|(call, placed)| call > placed) {
        report.add(SAKE_MJS, 1, "jit_instantiate が、初回呼び出しを済ませる前にブロックを置く (遅延コンパイルが最初の実行に紛れる)");
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 9] = [per_sake_serial, no_call, no_restore, keeps_wrong_code, shared_bytes, wrong_flags, wrong_tf, wrong_interpret, threaded_ab];

/// 自己試験: 前後の比較を背景のスレッドのある子プロセスで測る。
fn threaded_ab(repo: &mut Repo) {
    repo.edit(BENCH_MJS, |text| text.replace(&["[\"--single", "-threaded\", new URL"].concat(), "[new URL"));
}

/// 自己試験: 通し番号を sake.mjs の写しごとに数える。
fn per_sake_serial(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(&["\nglobalThis[FRESH_", "SERIAL] ??= { next: 0 };\nconst freshSerial = globalThis[FRESH_SERIAL];\n"].concat(), "\nconst freshSerial = { next: 0 };\n"));
}

/// 自己試験: 初回呼び出しをしない。
fn no_call(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(&["          const codes = runs.map((run) => ", "run(1n));\n"].concat(), "          const codes = runs.map(() => INTERPRET);\n"));
}

/// 自己試験: 状態の記憶を書き戻さない。
fn no_restore(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(&["          this.stateWords.set(this.saved", "State);\n"].concat(), ""));
}

/// 自己試験: Interpret でなくても読み込みを続ける。
fn keeps_wrong_code(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace(&["if (codes.some((code) => code !== INTER", "PRET)) return -1;"].concat(), "if (codes.some((code) => code < 0)) return -1;"));
}

/// 自己試験: ゲートが同じバイト列で測る。
fn shared_bytes(repo: &mut Repo) {
    repo.edit(BENCH_MJS, |text| text.replace(&["quiet: true, fresh", "Blocks: true"].concat(), "quiet: true"));
}

/// 自己試験: EFLAGS の位置が食い違う。
fn wrong_flags(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const FLAGS = 36;", "const FLAGS = 40;"));
}

/// 自己試験: TF の値が食い違う。
fn wrong_tf(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const TF = 1 << 8;", "const TF = 1 << 9;"));
}

/// 自己試験: Interpret の番号が食い違う。
fn wrong_interpret(repo: &mut Repo) {
    repo.edit(SAKE_MJS, |text| text.replace("const INTERPRET = 4;", "const INTERPRET = 1;"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "v8-first-call",
    kind: crate::Kind::Pin,
    about: "Node のホストは読み込んだブロックを TF を立てて一度呼び、V8 の遅延コンパイルを読み込みに数える (状態は書き戻し、Interpret でなければ失敗)。TF・EFLAGS の位置・Interpret の番号は Rust と同じ。性能のゲートはブロックのバイト列を毎回違えて測る",
    check: v8_first_call,
    breaks: &BREAKS,
};
