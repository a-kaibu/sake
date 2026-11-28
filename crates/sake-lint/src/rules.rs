//! 規則と、それぞれが検出しなければならない壊し方。

use crate::{Rule, apis, arch, com, compat, dup, evidence, exceptions, jit, ledger, lints, node, replay, scope, size, ssa, ssa_ops, weekly, words};

pub(crate) const ROOT_MANIFEST: &str = "Cargo.toml";
pub(crate) const CPU_MANIFEST: &str = "crates/sake-cpu/Cargo.toml";
const SAKE_MANIFEST: &str = "crates/sake/Cargo.toml";
const TESTKIT_MANIFEST: &str = "crates/sake-testkit/Cargo.toml";
const VM_RS: &str = "crates/sake/src/win/vm.rs";
/// 互換層 (関数の表と、扱わない使い方を止める所)。
const USER_MSG_RS: &str = "crates/sake/src/win/user/msg.rs";
/// COM の仮想関数の表。
pub(crate) const DDRAW_VTABLES_RS: &str = "crates/sake/src/win/ddraw/vtables.rs";
use apis::{API_RS, APIS_TOML};
pub(crate) const CI: &str = ".github/workflows/ci.yml";

/// すべての規則。
pub const RULES: &[Rule] = &[
    Rule {
        id: "ARCH001-dependencies",
        about: "依存は architecture.toml の component が許したものだけ。どの crate も表にある",
        check: arch::dependencies,
        breaks: &[
            |repo| repo.append(CPU_MANIFEST, "[dependencies]\nkome.workspace = true"),
            |repo| repo.edit(SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nlibc = \"0.2\"\n")),
            |repo| repo.append(SAKE_MANIFEST, "[dependencies.tokio]\nversion = \"1\""),
            |repo| repo.append(SAKE_MANIFEST, "[target.'cfg(unix)'.dependencies.libc]\nversion = \"0.2\""),
            |repo| repo.edit(SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nsake-testkit.workspace = true\n")),
            |repo| repo.append(TESTKIT_MANIFEST, "[dependencies]\nsake.workspace = true"),
            |repo| repo.append("crates/kome-glue/Cargo.toml", "[package]\nname = \"x\""),
            |repo| repo.append(arch::ARCHITECTURE, "[component.ghost]\ndependencies = []\nunsafe = false\nmutable_globals = false"),
            arch::target_dependency,
        ],
    },
    Rule {
        id: "ARCH002-host-io",
        about: "ファイル・ネットワーク・プロセス・標準入出力・環境変数・スレッドは、表の host_io のファイルだけが触れる",
        check: arch::host_io,
        breaks: &[
            |repo| repo.append(VM_RS, &["fn leak() { let _ = std::", "fs::read(\"x\"); }"].concat()),
            |repo| repo.append(VM_RS, &["use std::{f", "s, io};"].concat()),
            |repo| repo.append("crates/sake-cpu/src/exec.rs", &["fn out() { let _ = std::io::std", "out(); }"].concat()),
            |repo| repo.edit(arch::ARCHITECTURE, |text| text.replace("host_io = [\"build.rs\", \"src/host/native.rs\", \"src/main.rs\"]", "host_io = [\"build.rs\", \"src/main.rs\"]")),
        ],
    },
    Rule {
        id: "ARCH003-real-time",
        about: "実時間は表の real_time のファイルだけが読む。ほかは kome の仮想時計を使う",
        check: arch::real_time,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &["fn now() { let _ = std::time::Ins", "tant::now(); }"].concat()),
            |repo| repo.append("crates/sake/src/run.rs", &["use std::{ti", "me::Instant};"].concat()),
            |repo| repo.append("crates/sake/src/run.rs", &["use std::{\n    collections::BTreeMap,\n    ti", "me::{Duration as D, Instant},\n};"].concat()),
            |repo| repo.edit(arch::ARCHITECTURE, |text| text.replace("real_time = [\"src/host/native.rs\"]", "real_time = [\"src/host/gone.rs\"]")),
        ],
    },
    Rule {
        id: "ARCH004-mutable-globals",
        about: "可変な大域の状態 (static mut、内部可変の static、thread_local) を持たない",
        check: arch::mutable_globals,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &["static mut ", "COUNT: u32 = 0;"].concat()),
            |repo| repo.append("crates/sake-cpu/src/exec.rs", &["static SEEN: core::sync::atomic::Ato", "micU32 = core::sync::atomic::AtomicU32::new(0);"].concat()),
            |repo| repo.append("crates/sake/src/win/mod.rs", &["thread_", "local! { static X: u32 = 0; }"].concat()),
        ],
    },
    Rule {
        id: "ARCH005-unsafe",
        about: "unsafe = false の component は unsafe を禁じた表を使い、unsafe を書かない",
        check: arch::unsafe_code,
        breaks: &[
            |repo| repo.append("crates/sake/src/mem.rs", &["fn raw() { uns", "afe {} }"].concat()),
            |repo| repo.edit(CPU_MANIFEST, |text| text.replace("unsafe_code = \"forbid\"\n", "")),
            |repo| repo.edit(arch::ARCHITECTURE, |text| text.replacen("unsafe = false", "unsafe = maybe", 1)),
        ],
    },
    Rule {
        id: "kome-pinned",
        about: "kome はワークスペースの一か所で、revision を固定して指定する",
        check: replay::kome_pinned,
        breaks: &[
            |repo| repo.edit(ROOT_MANIFEST, |text| replace_rev(text, "branch = \"main\"")),
            |repo| repo.edit(ROOT_MANIFEST, |text| replace_rev(text, "rev = \"d74ea60\"")),
            |repo| repo.edit(SAKE_MANIFEST, |text| text.replace("kome.workspace = true", "kome = { path = \"../../../kome/crates/kome\" }")),
        ],
    },
    Rule {
        id: "replay-complete",
        about: "記録が名乗る kome の revision はワークスペースと同じで、ビルドの識別を含む。ホストの契約に既定の実装を書かない",
        check: replay::replay_complete,
        breaks: &[
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace("pub const KOME_REVISION: &str = \"", "pub const KOME_REVISION: &str = \"0")),
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace(&[" build {BU", "ILD}"].concat(), "")),
            |repo| repo.edit(replay::BUILD_RS, |text| text.replace(&["rerun-if-changed={}\", cra", "tes.display()"].concat(), "rerun-if-changed={}\", manifest.display()")),
            |repo| repo.edit(replay::HOST_RS, |text| text.replace("    fn ran(&mut self, steps: u64);", "    fn ran(&mut self, steps: u64) {\n        let _ = steps;\n    }")),
        ],
    },
    Rule {
        id: "jit-shadow",
        about: "訳したコードは Wasm の if の中で影を初めて作らない (条件の外で作る)",
        check: jit::jit_shadow,
        breaks: &[jit::unshadowed],
    },
    Rule {
        id: "audio-pull",
        about: "音声の callback の側 (Ring::pull) は確保・ロック・待ちを書かない",
        check: crate::audio::pull_does_not_allocate,
        breaks: &[crate::audio::allocating_pull],
    },
    Rule {
        id: "verified-lines",
        about: "台帳の verified は Windows 実機の出力 (guest/*.golden) に実在する行を指し、どの関数にもある",
        check: crate::verified::verified_lines,
        breaks: &[crate::verified::renamed_line, crate::verified::loose_item, crate::verified::empty_list, crate::verified::missing_column],
    },
    Rule {
        id: "run-lifetime",
        about: "実行の識別はホストが実行ごとに出し (固定の InstanceId を作らない)、どの終わり方でもホストの資源を返す",
        check: crate::lifetime::run_lifetime,
        breaks: &[crate::lifetime::fixed_instance, crate::lifetime::stop_without_release, crate::lifetime::exit_without_release],
    },
    Rule {
        id: "user-default",
        about: "sake が手続きへ送るメッセージは、どれも sake の DefWindowProcA が扱う",
        check: crate::user::default_handles_sent,
        breaks: &[crate::user::unhandled_destroy, crate::user::unhandled_activation],
    },
    Rule {
        id: "guest-stdout",
        about: "縦断シナリオのゲストの入口は、書く前に標準出力のハンドルを取る",
        check: crate::guest::stdout_first,
        breaks: &[crate::guest::missing_stdout],
    },
    Rule {
        id: "user-queue-writes",
        about: "スレッドのメッセージの列への書き込みは msg::queue を通し、列が無いときに黙って捨てない",
        check: crate::user::queue_writes,
        breaks: &[crate::user::skipped_focus],
    },
    Rule {
        id: "session-surface",
        about: "公開の接続 (sake::session) は内部の型 (互換層の表、カーネル、実行統括) を見せない",
        check: crate::session::session_surface,
        breaks: &[crate::session::exposed_windows, crate::session::public_runtime],
    },
    Rule {
        id: "node-contract",
        about: "Node のホストの Rust と JavaScript で、関数の名前と状態の記憶の位置が一致する",
        check: node::node_contract,
        breaks: &[node::missing_import, node::missing_adapter_import, node::missing_export, node::state_size],
    },
    Rule {
        id: "bench-gate",
        about: "CI が性能のゲートを走らせ、記憶の予算が全ての内訳に上限を持ち (線形メモリの中の内訳は合計で二度数えない)、基準が測った値と同じ機械での実行時間の比を持つ",
        check: node::bench_gate,
        breaks: &[
            node::no_bench_job,
            node::no_audio_budget,
            |repo| repo.edit(node::BUDGET, |text| text.replace(&["\"guest\": { \"max_bytes\": 134217728, \"wit", "hin\": \"runtime\" }"].concat(), "\"guest\": { \"max_bytes\": 134217728 }")),
            |repo| repo.edit(node::BENCH, |text| text.replace(&["\"speed", "ups\": ["].concat(), "\"ratios\": [")),
        ],
    },
    Rule {
        id: "jit-store",
        about: "訳したコードの書き込みは書き換えの検出を通り、実行器は store の結果を Stored::of で作る",
        check: jit::jit_store,
        breaks: &[jit::direct_store, jit::own_status],
    },
    Rule {
        id: "ddraw-layout",
        about: "DirectDraw の構造体は desc.rs の型で欄を宣言の順に読み書きし、位置を数で書かない (大きさは sizeof と照合する)",
        check: com::ddraw_layout,
        breaks: &[com::offset_reader, |repo| repo.append("crates/sake/src/win/ddraw/api.rs", &["const DESC", "_CAPS: usize = 104;"].concat()), |repo| repo.edit(com::DESC_RS, |text| text.replace("DESC_LEN == 124 && ", ""))],
    },
    Rule {
        id: "jit-hot-path",
        about: "演算の import の答えは呼び出しごとに確保せず、受け口の二語目は Packer の覚えた値で答える",
        check: jit::jit_hot_path,
        breaks: &[
            |repo| repo.append(jit::HELPERS, "fn f() -> Vec<i32> { Vec::new() }"),
            |repo| repo.edit("crates/sake-wasmi/src/lib.rs", |text| text.replace("let mut args = [0i32; helpers::MAX_ARGS];", "let mut args = vec![0i32; 5];")),
            |repo| repo.edit(crate::node::EXPORTS_RS, |text| text.replace("PACKER.with(|packer| packer.borrow_mut().packed(index, word, [a0, a1, a2, a3, a4]))", "adapter::packed(index, word, [a0, a1, a2, a3, a4])")),
        ],
    },
    Rule {
        id: "no-bulk-copies",
        about: "Window と Image は Clone を実装せず (借りるか受け取る)、一行の矩形は列の帯だけを読み書きする",
        check: crate::user::no_bulk_copies,
        breaks: &[
            |repo| repo.edit(crate::user::WINDOW_RS, |text| text.replace("#[derive(Debug, PartialEq, Eq)]\npub struct Window {", "#[derive(Clone, Debug, PartialEq, Eq)]\npub struct Window {")),
            |repo| repo.append("crates/sake/src/win/user/api.rs", &["fn f(win: &Windows) { let _ = win.user.window(1)", ".cloned(); }"].concat()),
            |repo| repo.edit(crate::user::DRAW_RS, |text| text.replace(&["layout", ".span("].concat(), "layout.band_span(")),
            |repo| repo.edit(crate::user::PE_RS, |text| text.replace("#[derive(Debug, PartialEq, Eq)]\npub struct Image {", "#[derive(Clone, Debug, PartialEq, Eq)]\npub struct Image {")),
            |repo| repo.edit(crate::user::LOAD_RS, |text| text.replace("    image: Image,\n", "    image: &Image,\n")),
        ],
    },
    Rule {
        id: "unsafe-entry",
        about: "実 CPU で機械語を呼ぶ oracle の入口は unsafe fn で、# Safety に呼び出し側の約束を書く",
        check: lints::unsafe_entry,
        breaks: &[|repo| repo.edit(lints::ORACLE_RS, |text| text.replace(&["pub unsafe", " fn run("].concat(), "pub fn run("))],
    },
    Rule {
        id: "ssa-rewrite",
        about: "Guest SSA のブロックの実行は、自分の命令を (別名からも) 書き換えたらその命令の後で止まる",
        check: ssa::ssa_rewrite,
        breaks: &[ssa::unwatched_write, ssa::no_stop_after_rewrite],
    },
    Rule {
        id: "ssa-ledger",
        about: "Guest SSA が持ち上げない命令の種類は、どれも台帳 docs/ssa-ops.toml に理由・予定の段・確かめる試験と一緒に並ぶ",
        check: ssa_ops::ssa_ledger,
        breaks: &[ssa_ops::new_kind, ssa_ops::stale_test, ssa_ops::missing_why, ssa_ops::duplicate_row],
    },
    Rule {
        id: "ssa-atomic",
        about: "LOCK とメモリとの XCHG は命令の不可分さとして Guest SSA に残り、変換はそれを越えて読み出しを使い回さない",
        check: ssa::ssa_atomic,
        breaks: &[
            |repo| repo.edit(ssa::DECODE_RS, |text| text.replace(&["prefixes.lock |", "| implicit"].concat(), "prefixes.lock")),
            |repo| repo.edit(ssa::LIFT_RS, |text| text.replace(&["inst.op, inst.atom", "icity, next"].concat(), "inst.op, Atomicity::Plain, next")),
            |repo| repo.edit(ssa::DEDUPE_RS, |text| text.replace(&["        if lock", "ed(k) {"].concat(), "        if false {")),
            |repo| repo.edit(ssa::SMT_RS, |text| text.replace(&["(x.first, x.end, x.atom", "icity)"].concat(), "(x.first, x.end, x.first)")),
        ],
    },
    Rule {
        id: "minimize-keeps",
        about: "記録の縮小は選んだ失敗の条件を保ち、短い転送は運んだ分の後の続きだけをまとめ、書き込みの終端に内容を求めない",
        check: replay::minimize_keeps,
        breaks: &[
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace(&["keep.holds(trace, &outcome, &cand", "idate)"].concat(), "true")),
            |repo| repo.edit(replay::SCRIPTED_RS, |text| text.replace(&["if part.transfer != transfer.af", "ter(done)?"].concat(), "if false")),
            |repo| repo.edit(replay::SCRIPTED_RS, |text| text.replace(&["transferred } if re", "ads =>"].concat(), "transferred } =>")),
        ],
    },
    Rule {
        id: "translated-sees-all",
        about: "翻訳した実行と参照実行器の比較は、ホストから見えた全て (出力・画面・音・ファイル・開いたファイル) を比べる",
        check: jit::translated_sees_all,
        breaks: &[
            |repo| repo.edit(jit::TRANSLATED_RS, |text| text.replace(&["(outcome, host.se", "en())"].concat(), "(outcome, host.seen().stdout)")),
            |repo| repo.edit(jit::FAKE_RS, |text| text.replace(&["runs: _, r", "an }"].concat(), "..}")),
        ],
    },
    Rule {
        id: "synth-chains",
        about: "任意の呼び出しの列は前の呼び出しの結果 (ハンドル) と名前のファイル名を渡せ、作る・使う・閉じるの列を試す",
        check: evidence::synth_chains,
        breaks: &[
            |repo| repo.edit(evidence::SYNTH_RS, |text| text.replace(&["        code.push(0x", "A3);\n"].concat(), "")),
            |repo| repo.edit(evidence::SYNTH_RS, |text| text.replace(&["6 | 7 if earlier > 0 => Arg::Res", "ult(earlier.saturating_sub(1)),"].concat(), "")),
        ],
    },
    Rule {
        id: "dup",
        about: "同じ処理を二か所に書かない (関数・局所の名前だけ違う関数・表)。意図した写しは docs/dup-known.tsv に理由を書く",
        check: dup::dup,
        breaks: &[dup::copied_function, dup::renamed_function, dup::copied_table],
    },
    Rule {
        id: "jit-cache",
        about: "翻訳の置き場から外した module は実行器へ返し、置き場はメモリ (Backing::space)・境界・実行ごとに分かれる",
        check: jit::jit_cache,
        breaks: &[jit::kept_module, jit::ignored_gate, jit::one_space, jit::no_begin, jit::kept_instance],
    },
    Rule {
        id: "jit-tier",
        about: "最適化の段 (sake-wasm の tier.rs) は演算の import を呼ばずメモリの読み書きの import だけを使い、繰り返しが残す欄だけ書き戻しを飛ばす",
        check: jit::jit_tier,
        breaks: &[
            |repo| repo.append(jit::TIER, "fn add(t: &mut Tier<'_>) { t.op(Instruction::Call(Import::Add.index())); }"),
            |repo| repo.remove(jit::TIER),
            jit::unkept_writeback,
        ],
    },
    Rule {
        id: "weekly-checks",
        about: "週次のジョブが fuzz の全ての対象と製品のコードの変異試験を走らせ、結果を Issue にする",
        check: weekly::weekly_checks,
        breaks: &[
            |repo| repo.edit(weekly::WEEKLY, |text| text.replace("target: [decode, pe, gate]", "target: [decode, gate]")),
            |repo| repo.append(weekly::FUZZ_MANIFEST, "[[bin]]\nname = \"extra\"\npath = \"fuzz_targets/extra.rs\""),
            |repo| repo.edit(weekly::WEEKLY, |text| text.replace("run: scripts/ci/weekly-report.sh", "run: true")),
            |repo| repo.edit(weekly::WEEKLY, |text| text.replace("  schedule:\n", "  push:\n")),
            |repo| repo.edit(weekly::MUTANTS, |text| text.replace(", \"crates/sake/src/**/*.rs\"", "")),
            |repo| repo.edit(weekly::WEEKLY, |text| text.replace(&["weekly-report.sh rep", "orts 16"].concat(), "weekly-report.sh reports 15")),
            |repo| repo.edit("scripts/ci/weekly-report.sh", |text| text.replace(&["[ -z \"$miss", "ing\" ] && "].concat(), "")),
        ],
    },
    Rule {
        id: "required-lints",
        about: "コンパイラと clippy の禁止事項を緩めない。各クレートはその表を使う",
        check: lints::required_lints,
        breaks: &[
            |repo| repo.edit(ROOT_MANIFEST, |text| text.replace("unwrap_used = \"deny\"\n", "")),
            |repo| repo.edit(ROOT_MANIFEST, |text| text.replace("arithmetic_side_effects = \"deny\"", "arithmetic_side_effects = \"warn\"")),
            |repo| repo.edit(CPU_MANIFEST, |text| text.replace("unsafe_code = \"forbid\"\n", "")),
            |repo| repo.edit(TESTKIT_MANIFEST, |text| text.replace("[lints]\nworkspace = true", "")),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("omits = [\"arithmetic_side_effects\"]", "omits = [\"arithmetic_side_effects\", \"panic\"]")),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"crates/sake-cpu/Cargo.toml\"", "location = \"crates/sake/Cargo.toml\"")),
        ],
    },
    Rule {
        id: "unsafe-outside-workspace",
        about: "ワークスペースの外 (checks/) の unsafe は、docs/exceptions.toml に例外がある所だけ",
        check: scope::unsafe_outside,
        breaks: &[
            |repo| repo.append("checks/other/src/lib.rs", &["pub fn f() { uns", "afe {} }"].concat()),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"checks/x86-oracle\"", "location = \"checks/gone\"")),
        ],
    },
    Rule {
        id: "flux-scope",
        about: "篩型の検査を CI で走らせ、sake-cpu で有効にし、検査を外す属性は docs/exceptions.toml の例外だけ",
        check: scope::flux_scope,
        breaks: &[
            |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/flux.sh", "run: echo flux")),
            |repo| repo.edit(scope::FLUX_SH, |text| text.replace(&["s/^    if count == 0 {$/    if count == 3", "2 {/"].concat(), "s/    let count = count % 32;/    let count = count \\& 31;/")),
            |repo| repo.edit(CPU_MANIFEST, |text| text.replace("[package.metadata.flux]\nenabled = true", "[package.metadata.flux]\nenabled = false")),
            |repo| repo.append(VM_RS, &["#[flux_rs::tru", "sted]\nfn unchecked() {}"].concat()),
        ],
    },
    Rule {
        id: "invariants-ledger",
        about: "docs/invariants.toml の各不変条件が、一つずつの識別子と実在する持ち主・試験・証明を持つ",
        check: ledger::invariants,
        breaks: &[
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("id = \"CPU-2\"", "id = \"CPU-1\"", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("::a_faulting_store_changes_nothing", "::a_faulting_store_is_fine", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("\"bit_scan_finds_a_set_bit\"", "\"bit_scan_is_right\"", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("owner = \"crates/sake/src/run.rs\"", "owner = \"crates/sake/src/gone.rs\"", 1)),
        ],
    },
    Rule {
        id: "test-budget",
        about: "試験は一つずつの上限と全体の予算の下で動き、docs/tests.txt の試験が全て実在する (走った試験の集まりとの照合は scripts/ci/test.sh)",
        check: scope::test_budget,
        breaks: &[
            |repo| repo.edit(".config/nextest.toml", |text| text.replacen("slow-timeout = { period = \"10s\", terminate-after = 3 }", "slow-timeout = \"10s\"", 1)),
            |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("TOTAL_SECONDS=60", "TOTAL_SECONDS=")),
            |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("cargo nextest run --workspace --locked --profile ci", "cargo test --workspace")),
            |repo| repo.edit(scope::TESTS_TXT, |_| String::new()),
            |repo| repo.edit("crates/sake/tests/reclaim.rs", |text| text.replace(&["fn a_reused_host", "_does_not_give_an_old_completion_to_a_new_run("].concat(), "fn renamed(")),
            |repo| repo.edit(scope::TESTS_TXT, |text| format!("zzz last\n{text}")),
        ],
    },
    Rule {
        id: "file-size",
        about: "Rust のファイルのコードは 500 行まで。超えるものは docs/exceptions.toml に理由を書く",
        check: size::file_size,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &"const X: u8 = 0;\n".repeat(size::FILE_LINES)),
        ],
    },
    Rule {
        id: "function-size",
        about: "関数は 120 行まで。網羅的な match などは docs/exceptions.toml に理由を書く",
        check: size::function_size,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &format!("fn long() {{\n{}}}", "    let _ = 0;\n".repeat(size::FUNCTION_LINES))),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"crates/sake-cpu/src/exec/execute.rs#execute\"", "location = \"crates/sake-cpu/src/exec/execute.rs#other\"")),
        ],
    },
    Rule {
        id: "exceptions-ledger",
        about: "例外は既知の規則・実在する場所・理由・実在する代わりの試験を持つ",
        check: exceptions::ledger,
        breaks: &[
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replacen("rule = \"required-lints\"", "rule = \"no-such-rule\"", 1)),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replacen("#add_and_sub_stay_in_width", "#add_and_sub_are_right", 1)),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.lines().filter(|line| !line.starts_with("reason")).map(|line| format!("{line}\n")).collect()),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"checks/x86-oracle\"", "location = \"checks/x86-gone\"")),
        ],
    },
    Rule {
        id: "no-local-allow",
        about: "その場で lint を黙らせない (allow / expect 属性を書かない)",
        check: lints::no_local_allow,
        breaks: &[
            |repo| repo.append(API_RS, &format!("{}(dead_code)]\nfn unused() {{}}", ["#[al", "low"].concat())),
            |repo| repo.append("crates/sake-cpu/src/lib.rs", &format!("{}(clippy::all)]", ["#![ex", "pect"].concat())),
        ],
    },
    Rule {
        id: "escape-comments",
        about: "コメントに書いて実装を簡単にしない (escape-words.txt の語を書かない)",
        check: words::escape_comments,
        breaks: &[
            |repo| repo.append(VM_RS, &format!("// {}: MEM_RESET", words::native_word())),
            |repo| repo.append("guest/win.h", &format!("/* {} */", words::first_word())),
            |repo| repo.append("docs/architecture.md", &format!("この節は{}。", words::native_word())),
        ],
    },
    Rule {
        id: "no-skipped-tests",
        about: "試験を外す属性を書かない (走らない試験は合格に混ざる)",
        check: words::no_skipped_tests,
        breaks: &[|repo| repo.append("crates/sake/tests/headless.rs", &format!("#[test]\n#[{}]\nfn later() {{}}", words::skip_word()))],
    },
    Rule {
        id: "api-ledger",
        about: "実装している関数の表と docs/apis.toml が一致し、扱わない使い方は全て台帳にある",
        check: apis::api_ledger,
        breaks: &[
            |repo| repo.edit(APIS_TOML, |text| text.replacen("name = \"SetEvent\"", "name = \"ResetEvent\"", 1)),
            |repo| repo.edit(APIS_TOML, |text| text.replacen("args = 2", "args = 3", 1)),
            |repo| repo.edit(API_RS, |text| text.replacen("\"名前つきのイベント\"", "\"名前の付いたイベント\"", 1)),
            |repo| repo.edit(VM_RS, |text| text.replacen("\"PAGE_EXECUTE\"", "\"PAGE_EXECUTE (実行だけ)\"", 1)),
            |repo| repo.edit(USER_MSG_RS, |text| text.replacen("\"別のスレッドのウィンドウへの送信\"", "\"別のスレッドへの送信\"", 1)),
            |repo| repo.edit(APIS_TOML, |text| text.replacen("    \"領域の指定\",\n", "    \"領域の指定\",\n    \"もう止めない使い方\",\n", 1)),
            |repo| repo.edit(DDRAW_VTABLES_RS, |text| text.replacen("\"IDirectDrawSurface7::Lock\", lock, 5", "\"IDirectDrawSurface7::Lock\", lock, 4", 1)),
        ],
    },
    Rule {
        id: "com-vtables",
        about: "COM の仮想関数の表は SDK の順 (guest/ddraw.h) と同じ並びで、行の名前は表のインターフェイスのもので、全て com.rs の一覧にある",
        check: com::com_vtables,
        breaks: &[
            com::swapped,
            |repo| repo.edit(com::VTABLES_RS, |text| text.replacen("Slot::Missing(\"IDirectDrawSurface7::Flip\")", "Slot::Missing(\"IDirectDraw7::Flip\")", 1)),
            |repo| repo.edit(com::COM_RS, |text| text.replacen("    &super::ddraw::vtables::IDIRECTDRAWCLIPPER,\n", "", 1)),
            |repo| repo.edit(com::DDRAW_H, |text| text.replacen("METHOD(get_caps, DD *self", "METHOD(get_kaps, DD *self", 1)),
            |repo| repo.edit(com::VTABLES_RS, |text| text.replacen("        Slot::Missing(\"IDirectDrawClipper::SetClipList\"),\n", "", 1)),
        ],
    },
    Rule {
        id: "compat-titles",
        about: "製品のコードは作品で分岐しない (実行ファイルの名前・互換設定の作品の名前と SHA-256 を書かず、実行ファイルを計るのは照合と記録だけ)。互換設定は対象と、回避策ごとに設定・値・理由・条件・検証結果を持つ",
        check: compat::compat_titles,
        breaks: &[
            |repo| repo.append("crates/sake/src/win/user/api.rs", "fn quirk(name: &str) -> bool { name == \"Game.EXE\" }"),
            |repo| {
                repo.append("compat/sample.toml", "[target]\ntitle = \"見本の作品\"\nsha256 = \"00\"\n");
                repo.append("crates/sake/src/run.rs", "const TITLE: &str = \"見本の作品\";");
            },
            |repo| repo.append("crates/sake/src/win/api.rs", "fn id(image: &[u8]) -> [u8; 32] { sha2::Sha256::digest(image).into() }"),
            |repo| repo.append("compat/sample.toml", "[target]\ntitle = \"t\"\nsha256 = \"00\"\n\n[[workaround]]\nsetting = \"speakers\"\nvalue = \"none\"\ncondition = \"c\"\nverified = \"v\"\n"),
            |repo| repo.edit(compat::COMPAT_RS, |text| text.replace("pub fn apply(", "pub fn use_on(")),
        ],
    },
    Rule {
        id: "ssa-validated",
        about: "Guest SSA のブロックを変換する関数は、どれも翻訳の検証の試験 (tests/ssa/smt.rs) が z3 で前後の同値 (unsat) を確かめ、全ての試験を走らせる CI のジョブは z3 を入れる",
        check: ssa::ssa_validated,
        breaks: &[
            |repo| repo.append("crates/sake-ssa/src/simplify.rs", "/// 二度の簡約。\npub fn twice(block: &Block) -> Block { simplify(&simplify(block)) }"),
            |repo| repo.edit(ssa::SMT_TESTS, |text| text.replace("fn simplify_is_equivalent_", "fn simplify_runs_")),
            |repo| repo.edit(ssa::SMT_TESTS, |text| text.replace("assert_eq!(answer, \"unsat\"", "assert_ne!(answer, \"unknown\"")),
            |repo| repo.edit(CI, |text| text.replace("command -v z3 || sudo apt-get install -y --no-install-recommends z3", "command -v z3 || true")),
            |repo| repo.edit(crate::weekly::WEEKLY, |text| text.replace("          command -v z3 || sudo apt-get install -y --no-install-recommends z3\n", "")),
        ],
    },
    Rule {
        id: "proofs-listed",
        about: "Kani の証明と docs/proofs.tsv (検証条件と範囲) が一致する",
        check: evidence::proofs_listed,
        breaks: &[
            |repo| repo.append(evidence::PROOFS_RS, "#[kani::proof]\nfn another() {}"),
            |repo| repo.edit(evidence::PROOFS_TSV, |text| text.lines().skip(1).map(|line| format!("{line}\n")).collect()),
        ],
    },
    Rule {
        id: "golden-on-windows",
        about: "guest/ の .golden はどれも、CI の Windows 実機のジョブが実機の出力と比べる",
        check: evidence::golden_on_windows,
        breaks: &[
            |repo| repo.append("guest/other.golden", "x"),
            |repo| repo.edit("scripts/ci/windows.sh", |text| text.replace("guests=(headless window gdi audio input gui ddraw compute)", "guests=(headless window gdi audio input gui ddraw)")),
            |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/windows.sh", "run: true")),
        ],
    },
];

fn replace_rev(text: &str, with: &str) -> String {
    text.lines()
        .map(|line| {
            if line.starts_with("kome = ") {
                match (line.find("rev = \""), line.rfind('"')) {
                    (Some(start), Some(end)) => format!("{}{with}{}\n", line.get(..start).unwrap_or(""), line.get(end.saturating_add(1)..).unwrap_or("")),
                    (Some(_) | None, _) => format!("{line}\n"),
                }
            } else {
                format!("{line}\n")
            }
        })
        .collect()
}

/// マニフェストの `[section]` の中の項目の名前と、`[section.NAME]` の表の名前。
pub(crate) fn entries(manifest: &str, section: &str) -> Vec<(usize, String)> {
    let header = format!("[{section}]");
    let table = format!("[{section}.");
    let mut inside = false;
    let mut out = Vec::new();
    for (at, line) in manifest.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            if let Some(name) = line.strip_prefix(table.as_str()).and_then(|rest| rest.strip_suffix(']')) {
                out.push((at.saturating_add(1), name.trim().trim_matches('"').to_owned()));
            }
            continue;
        }
        if inside && !line.is_empty() && !line.starts_with('#') {
            let name = line.split(['=', '.']).next().unwrap_or("").trim().to_owned();
            out.push((at.saturating_add(1), name));
        }
    }
    out
}
