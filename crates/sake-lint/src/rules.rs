//! 規則と、それぞれが検出しなければならない壊し方。

use crate::{Rule, apis, arch, tier, codepage, com, names, compat, contract, dup, evidence, exceptions, jit, ledger, lints, node, replay, scope, size, ssa, ssa_ops, typed, weekly, words};

pub(crate) const ROOT_MANIFEST: &str = "Cargo.toml";
pub(crate) const CPU_MANIFEST: &str = "crates/sake-cpu/Cargo.toml";
pub(crate) const SAKE_MANIFEST: &str = "crates/sake/Cargo.toml";
pub(crate) const TESTKIT_MANIFEST: &str = "crates/sake-testkit/Cargo.toml";
pub(crate) const VM_RS: &str = "crates/sake/src/win/vm.rs";
/// 互換層 (関数の表と、扱わない使い方を止める所)。
pub(crate) const USER_MSG_RS: &str = "crates/sake/src/win/user/msg.rs";
/// COM の仮想関数の表。
pub(crate) const DDRAW_VTABLES_RS: &str = "crates/sake/src/win/ddraw/vtables.rs";
use apis::API_RS;
pub(crate) const CI: &str = ".github/workflows/ci.yml";

/// すべての規則。
pub const RULES: &[Rule] = &[
    Rule {
        id: "ARCH001-dependencies", kind: crate::Kind::Structure,
        about: "依存は architecture.toml の component が許したものだけ。どの crate も表にある",
        check: arch::dependencies,
        breaks: &arch::DEPENDENCY_BREAKS,
    },
    Rule {
        id: "ARCH002-host-io", kind: crate::Kind::Structure,
        about: "ファイル・ネットワーク・プロセス・標準入出力・環境変数・スレッド・外の関数・Path の問い合わせ・panic の hook は、表の host_io のファイルだけが触れる",
        check: arch::host_io,
        breaks: &arch::HOST_IO_BREAKS,
    },
    Rule {
        id: "ARCH003-real-time", kind: crate::Kind::Structure,
        about: "実時間は表の real_time のファイルだけが読む。ほかは kome の仮想時計を使う",
        check: arch::real_time,
        breaks: &arch::REAL_TIME_BREAKS,
    },
    Rule {
        id: "ARCH004-mutable-globals", kind: crate::Kind::Structure,
        about: "可変な大域の状態は表の thread_locals (thread_local!) と process_globals (static mut、内部可変の static) のファイルだけが持つ",
        check: arch::mutable_globals,
        breaks: &arch::GLOBAL_BREAKS,
    },
    Rule {
        id: "ARCH006-test-isolation", kind: crate::Kind::Structure,
        about: "試験は並べて走っても互いを壊さない: 一時ディレクトリは Scratch だけ、作業ディレクトリと環境変数を書き換えない、試験がプロセスで共有する可変な static を持たない",
        check: arch::test_isolation,
        breaks: &arch::ISOLATION_BREAKS,
    },
    Rule {
        id: "ARCH007-determinism", kind: crate::Kind::Structure,
        about: "種が乱数のハッシュの入れ物 (HashMap・HashSet・RandomState・DefaultHasher) を使わない。順序と結果は実行ごとに同じ",
        check: arch::determinism,
        breaks: &arch::DETERMINISM_BREAKS,
    },
    Rule {
        id: "ARCH005-unsafe", kind: crate::Kind::Structure,
        about: "unsafe = false の component は unsafe を禁じた表を使い、unsafe を書かない",
        check: arch::unsafe_code,
        breaks: &[
            |repo| repo.append("crates/sake/src/mem.rs", &["fn raw() { uns", "afe {} }"].concat()),
            |repo| repo.edit(CPU_MANIFEST, |text| text.replace("unsafe_code = \"forbid\"\n", "")),
            |repo| repo.edit(arch::ARCHITECTURE, |text| text.replacen("unsafe = false", "unsafe = \"maybe\"", 1)),
        ],
    },
    Rule {
        id: "kome-pinned", kind: crate::Kind::Structure,
        about: "kome はワークスペースの一か所で、revision を固定して指定する",
        check: replay::kome_pinned,
        breaks: &[
            |repo| repo.edit(ROOT_MANIFEST, |text| replay::replace_rev(text, "branch = \"main\"")),
            |repo| repo.edit(ROOT_MANIFEST, |text| replay::replace_rev(text, "rev = \"d74ea60\"")),
            |repo| repo.edit(SAKE_MANIFEST, |text| text.replace("kome.workspace = true", "kome = { path = \"../../../kome/crates/kome\" }")),
            |repo| repo.edit(ROOT_MANIFEST, |text| text.replacen("kome-contract = { git = \"https://github.com/komodaru/kome\", rev = \"", "kome-contract = { git = \"https://github.com/komodaru/kome\", rev = \"0", 1)),
        ],
    },
    replay::KOME_OBSERVE_RULE,
    Rule {
        id: "replay-complete", kind: crate::Kind::Structure,
        about: "記録が名乗る kome の revision はワークスペースと同じで、ビルドの識別を含む。ホストの契約に既定の実装を書かない",
        check: replay::replay_complete,
        breaks: &[
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace("pub const KOME_REVISION: &str = \"", "pub const KOME_REVISION: &str = \"0")),
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace(&[" build {BU", "ILD}"].concat(), "")),
            replay::no_crt_bytes, replay::no_build_dir, replay::no_build_rs, replay::no_crt_sources,
            |repo| repo.edit(replay::BUILD_RS, |text| text.replace(&["rerun-if-changed={}\", cra", "tes.display()"].concat(), "rerun-if-changed={}\", manifest.display()")),
            |repo| repo.edit(replay::HOST_RS, |text| text.replace("    fn ran(&mut self, steps: u64);", "    fn ran(&mut self, steps: u64) {\n        let _ = steps;\n    }")),
        ],
    },
    Rule {
        id: "jit-shadow", kind: crate::Kind::Pin,
        about: "訳したコードは Wasm の if の中で影を初めて作らない (条件の外で作る)",
        check: jit::jit_shadow,
        breaks: &[jit::unshadowed],
    },
    Rule {
        id: "verified-lines", kind: crate::Kind::Ledger,
        about: "台帳の verified は Windows 実機の出力 (guest/*.golden) に実在する行を指し、どの関数にもある",
        check: crate::verified::verified_lines,
        breaks: &[crate::verified::renamed_line, crate::verified::loose_item, crate::verified::empty_list, crate::verified::missing_column],
    },
    Rule {
        id: "run-lifetime", kind: crate::Kind::Structure,
        about: "実行の識別はホストが実行ごとに出し (固定の InstanceId を作らない)、どの終わり方でもホストの資源を返す",
        check: crate::lifetime::run_lifetime,
        breaks: &[crate::lifetime::fixed_instance, crate::lifetime::stop_without_release, crate::lifetime::exit_without_release, crate::lifetime::release_in_comment, crate::lifetime::aliased_instance, crate::lifetime::release_in_string],
    },
    Rule {
        id: "backing-reclaims", kind: crate::Kind::Pin,
        about: "kome の実体の回収の知らせは reclaimed が内容の台帳に照らして一か所で処理し (置けなかった実体の回収を不整合にせず、台帳に無い実体の回収を検出する)、Backings::insert は内容を置く前に台帳の項目を作る",
        check: crate::reclaim::backing_reclaims,
        breaks: &[crate::reclaim::dropped_result, crate::reclaim::ignored_reclaim, crate::reclaim::ledger_after_place],
    },
    Rule {
        id: "user-default", kind: crate::Kind::Ledger,
        about: "sake が手続きへ送るメッセージは、どれも sake の DefWindowProcA が扱う",
        check: crate::user::default_handles_sent,
        breaks: &[crate::user::unhandled_destroy, crate::user::unhandled_activation],
    },
    Rule {
        id: "guest-stdout", kind: crate::Kind::Structure,
        about: "縦断シナリオのゲストの入口は、書く前に標準出力のハンドルを取る",
        check: crate::guest::stdout_first,
        breaks: &[crate::guest::missing_stdout],
    },
    Rule {
        id: "guest-seh", kind: crate::Kind::Structure,
        about: "SEH のハンドラを積むゲストは /SAFESEH:NO で作るか SafeSEH の表か NO_SEH の像を確かめるゲストで、RtlUnwind は EBX・ESI・EDI を保つ unwind_to で、登録のハンドラは ESP を戻す call_handler で呼ぶ",
        check: crate::guest::seh,
        breaks: &[crate::guest::default_safeseh, crate::guest::direct_unwind, crate::guest::direct_handler],
    },
    Rule {
        id: "user-queue-writes", kind: crate::Kind::Structure,
        about: "スレッドのメッセージの列への書き込みは msg::queue を通し、列が無いときに黙って捨てない",
        check: crate::user::queue_writes,
        breaks: &[crate::user::skipped_focus],
    },
    Rule {
        id: "session-surface", kind: crate::Kind::Structure,
        about: "公開の接続 (sake::session) は内部の型 (互換層の表、カーネル、実行統括) を見せない",
        check: crate::session::session_surface,
        breaks: &[crate::session::exposed_windows, crate::session::public_runtime],
    },
    Rule {
        id: "node-contract", kind: crate::Kind::Ledger,
        about: "Node のホストの Rust と JavaScript で、関数の名前、状態の記憶の位置、記憶域の失敗の番号が一致する",
        check: node::node_contract,
        breaks: &[node::missing_import, node::missing_adapter_import, node::unpassed_exports, node::missing_export, node::state_size, node::storage_code],
    },
    Rule {
        id: "bench-gate", kind: crate::Kind::Structure,
        about: "CI が性能のゲート (Node のゲートと sake-bench の数のゲート・性能契約) を走らせ、記憶の予算が全ての内訳に上限を持ち (線形メモリの中の内訳は合計で二度数えない)、基準が測った値と同じ機械での実行時間の比を持ち、時間を記録した機械の時間と比べない",
        check: node::bench_gate,
        breaks: &[
            node::no_bench_job,
            node::no_audio_budget,
            |repo| repo.edit(node::BUDGET, |text| text.replace(&["\"guest\": { \"max_bytes\": 134217728, \"wit", "hin\": \"runtime\" }"].concat(), "\"guest\": { \"max_bytes\": 134217728 }")),
            |repo| repo.edit(node::BENCH, |text| text.replace(&["\"speed", "ups\": ["].concat(), "\"ratios\": [")),
            node::absolute_time_gate,
            node::no_counts_gate,
        ],
    },
    Rule { id: "rebuild-one-copy", kind: crate::Kind::Pin, about: crate::rebuild::ABOUT, check: crate::rebuild::one_copy, breaks: &[crate::rebuild::copied_guest, crate::rebuild::loosened_limit, crate::rebuild::fewer_sizes] },
    Rule { id: "private-records", kind: crate::Kind::Structure, about: crate::records::ABOUT, check: crate::records::private_records, breaks: &[crate::records::public_field, crate::records::id_in_windows, crate::records::record_outside] },
    Rule { id: "narrow-env", kind: crate::Kind::Structure, about: crate::env::ABOUT, check: crate::env::narrow_env, breaks: &[crate::env::public_backings, crate::env::public_outgoing, crate::env::moved_env] },
    Rule { id: "neutral-region", kind: crate::Kind::Structure, about: crate::blocks::ABOUT, check: crate::blocks::neutral_region, breaks: &[crate::blocks::base_in_region, crate::blocks::plain_is_blocks, crate::blocks::fast_asks_region, crate::blocks::reference_gives_blocks] },
    Rule { id: "tier-steps", kind: crate::Kind::Pin, about: tier::ABOUT, check: tier::tier_steps, breaks: &[tier::by_first_block, tier::add_assign_steps, tier::optimized_exit_uncounted, tier::optimized_exit_counted_twice, tier::baseline_exit_in_optimized] },
    Rule {
        id: "jit-store", kind: crate::Kind::Pin,
        about: "訳したコードの書き込みは書き換えの検出を通り、実行器は store の結果を Stored::of で作る",
        check: jit::jit_store,
        breaks: &[jit::direct_store, jit::own_status],
    },
    Rule {
        id: "ddraw-layout", kind: crate::Kind::Structure,
        about: "DirectDraw の構造体は desc.rs の型で欄を宣言の順に読み書きし、位置を数で書かない (大きさは sizeof と照合する)",
        check: com::ddraw_layout,
        breaks: &[com::offset_reader, |repo| repo.append("crates/sake/src/win/ddraw/api.rs", &["const DESC", "_CAPS: usize = 104;"].concat()), |repo| repo.edit(com::DESC_RS, |text| text.replace("DESC_LEN == 124 && ", ""))],
    },
    Rule {
        id: "jit-hot-path", kind: crate::Kind::Pin,
        about: "受け口の二語目は演算の口が覚えた値で答える (演算し直さない)",
        check: jit::jit_hot_path,
        breaks: &[
            |repo| repo.edit(crate::node::EXPORTS_RS, |text| text.replace("HIGH.with(Cell::get)", "adapter::answer(Import::MulDiv, &[0; 5])[1]")),
        ],
    },
    Rule {
        id: "no-bulk-copies", kind: crate::Kind::Structure,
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
        id: "unsafe-entry", kind: crate::Kind::Structure,
        about: "実 CPU で機械語を呼ぶ oracle の入口は unsafe fn で、# Safety に呼び出し側の約束を書く",
        check: lints::unsafe_entry,
        breaks: &[|repo| repo.edit(lints::ORACLE_RS, |text| text.replace(&["pub unsafe", " fn run("].concat(), "pub fn run("))],
    },
    Rule {
        id: "ssa-rewrite", kind: crate::Kind::Pin,
        about: "Guest SSA のブロックの実行は、自分の命令を (別名からも) 書き換えたらその命令の後で止まる",
        check: ssa::ssa_rewrite,
        breaks: &[ssa::unwatched_write, ssa::no_stop_after_rewrite],
    },
    Rule {
        id: "ssa-ledger", kind: crate::Kind::Ledger,
        about: "Guest SSA が持ち上げない命令の種類は、どれも台帳 docs/ssa-ops.toml に理由・予定の段・確かめる試験と一緒に並ぶ",
        check: ssa_ops::ssa_ledger,
        breaks: &[ssa_ops::new_kind, ssa_ops::stale_test, ssa_ops::missing_why, ssa_ops::duplicate_row],
    },
    Rule {
        id: "ssa-atomic", kind: crate::Kind::Pin,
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
        id: "minimize-keeps", kind: crate::Kind::Pin,
        about: "記録の縮小は選んだ失敗の条件を保ち、短い転送は運んだ分の後の続きだけをまとめ、書き込みの終端に内容を求めない",
        check: replay::minimize_keeps,
        breaks: &[
            |repo| repo.edit(replay::TRACE_RS, |text| text.replace(&["keep.holds(trace, &outcome, &cand", "idate)"].concat(), "true")),
            |repo| repo.edit(replay::SCRIPTED_RS, |text| text.replace(&["if part.transfer != transfer.af", "ter(done)?"].concat(), "if false")),
            |repo| repo.edit(replay::SCRIPTED_RS, |text| text.replace(&["transferred } if re", "ads =>"].concat(), "transferred } =>")),
        ],
    },
    Rule {
        id: "translated-sees-all", kind: crate::Kind::Pin,
        about: "翻訳した実行と参照実行器の比較は、ホストから見えた全て (出力・画面・音・ファイル・開いたファイル) を比べる",
        check: jit::translated_sees_all,
        breaks: &[
            |repo| repo.edit(jit::TRANSLATED_RS, |text| text.replace(&["(outcome, host.se", "en())"].concat(), "(outcome, host.seen().stdout)")),
            |repo| repo.edit(jit::FAKE_RS, |text| text.replace(&["runs: _, ran, idle_aw", "aits: _ }"].concat(), "..}")),
        ],
    },
    Rule {
        id: "synth-chains", kind: crate::Kind::Pin,
        about: "任意の呼び出しの列は前の呼び出しの結果 (ハンドル) と名前のファイル名を渡せ、作る・使う・閉じるの列を試す",
        check: evidence::synth_chains,
        breaks: &evidence::SYNTH_BREAKS,
    },
    Rule {
        id: "dup", kind: crate::Kind::Structure,
        about: "同じ処理を二か所に書かない (関数・局所の名前だけ違う関数・表)。意図した写しは docs/dup-known.tsv に理由を書く",
        check: dup::dup,
        breaks: &[dup::copied_function, dup::renamed_function, dup::copied_table],
    },
    Rule {
        id: "jit-cache", kind: crate::Kind::Pin,
        about: "翻訳の置き場から外した module は実行器へ返し、置き場はメモリ (Backing::space)・境界・実行ごとに分かれ、頁の世代を確かめずに使うのはメモリの印 (Backing::stamp) が確かめた時と同じときだけ",
        check: jit::jit_cache,
        breaks: &[jit::kept_module, jit::ignored_gate, jit::unknown_stamp_trusted, jit::one_space, jit::no_begin, jit::kept_instance],
    },
    Rule {
        id: "jit-tier", kind: crate::Kind::Pin,
        about: "最適化の段 (sake-wasm の tier.rs) は演算の import を呼ばずメモリの読み書きの import だけを使い、繰り返しが残す欄だけ書き戻しを飛ばす",
        check: jit::jit_tier,
        breaks: &jit::TIER_BREAKS,
    },
    crate::link::RULE,
    crate::deadlines::RULE,
    crate::listed::RULE,
    crate::outputs::RULE,
    crate::owned::RULE,
    crate::rewrites::RULE,
    crate::ready::RULE, crate::divisions::RULE, crate::sse_tier::RULE, crate::xmm_halves::RULE, crate::packed_simd::RULE, crate::no_pie::RULE, crate::heaps::RULE, crate::wcflags::RULE, crate::mutexes::RULE, crate::curdir::RULE, crate::curdir::SYSTEM_RULE, crate::curdir::EMPTY_ROOT_RULE, crate::accel::RULE, crate::menus::RULE, crate::mixers::RULE, crate::mcinames::RULE, crate::secattrs::RULE, crate::coinit::RULE, crate::timecaps::RULE, crate::tickgrid::RULE, crate::trials::RULE, crate::nodeguests::RULE, crate::exenames::RULE, crate::menuitems::RULE, crate::menubar::RULE, crate::menudraw::RULE, crate::oncefirst::RULE, crate::olepicture::RULE, crate::selectedcaps::RULE, crate::translateaccel::RULE, crate::translateaccel::GRAYED_RULE, crate::apiargs::RULE, crate::insertmenu::RULE,
    crate::payload::RULE, crate::lazy_flags::RULE,
    crate::session::TESTS_RULE,
    crate::fast::OBSERVED_RULE,
    crate::fast::EMITTED_RULE,
    crate::fast::CODE_SET_RULE,
    crate::fast::CODE_IN_RUN_RULE,
    crate::tls::RULE,
    crate::license::RULE,
    crate::sections::RULE,
    crate::alias::RULE,
    crate::reuse::RULE,
    crate::x87::RULE,
    crate::x87::OPCODE_RULE, crate::sse::RULE,
    crate::addr16::RULE,
    crate::faults::RULE,
    crate::allocations::RULE,
    crate::flux_ice::RULE,
    crate::registry_codes::RULE,
    crate::query_scan::RULE,
    crate::api_shadow::RULE,
    crate::write_copy::RULE, crate::resource_lookup::RULE, crate::measured_indices::RULE, crate::unwind_record::RULE, crate::atom_refs::RULE, crate::shared_cursors::RULE, crate::logical_fonts::RULE,
    crate::caught_faults::RULE,
    crate::nls_table::RULE,
    crate::user::MOUSE_RULE,
    crate::crt::RULE,
    crate::cold::RULE,
    crate::first_call::RULE,
    crate::meter::RULE,
    crate::cost::RULE,
    crate::hot::RULE,
    crate::testfloat::RULE,
    weekly::RULE,
    crate::pins::FROZEN_RULE, crate::pins::GUARDS_RULE,
    Rule {
        id: "required-lints", kind: crate::Kind::Structure,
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
        id: "unsafe-outside-workspace", kind: crate::Kind::Structure,
        about: "ワークスペースの外 (checks/) の unsafe は、docs/exceptions.toml に例外がある所だけ",
        check: scope::unsafe_outside,
        breaks: &[
            |repo| repo.append("checks/other/src/lib.rs", &["pub fn f() { uns", "afe {} }"].concat()),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"checks/x86-oracle\"", "location = \"checks/gone\"")),
        ],
    },
    Rule {
        id: "flux-scope", kind: crate::Kind::Structure,
        about: "篩型の検査を CI で走らせ、製品の crate の全てで有効にし、Flux が確かめられない trait object の持ち主 (`Box<dyn ..>`) と組の欄の導いた `Clone` と可変の借りを含む組の型紙を持たず、検査を外す属性は docs/exceptions.toml の例外だけ",
        check: scope::flux_scope,
        breaks: scope::BREAKS,
    },
    Rule {
        id: "contracts", kind: crate::Kind::Structure,
        about: "製品の crate の全ての関数 (非公開も) が `# 契約` を持ち、「変える」「失敗」「拒む」が本体と食い違わず、証拠が実在する",
        check: contract::contracts,
        breaks: contract::BREAKS,
    },
    Rule {
        id: "invariants-ledger", kind: crate::Kind::Ledger,
        about: "docs/invariants.toml の各不変条件が、一つずつの識別子と実在する持ち主・試験・証明を持つ",
        check: ledger::invariants,
        breaks: &[
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("id = \"CPU-2\"", "id = \"CPU-1\"", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("::a_faulting_store_changes_nothing", "::a_faulting_store_is_fine", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("\"bit_scan_finds_a_set_bit\"", "\"bit_scan_is_right\"", 1)),
            |repo| repo.edit(ledger::INVARIANTS, |text| text.replacen("owner = \"crates/sake/src/run.rs\"", "owner = \"crates/sake/src/gone.rs\"", 1)),
        ],
    },
    scope::TEST_BUDGET,
    Rule {
        id: "file-size", kind: crate::Kind::Structure,
        about: "Rust のファイルのコードは 500 行まで。超えるものは docs/exceptions.toml に理由を書く",
        check: size::file_size,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &"const X: u8 = 0;\n".repeat(size::FILE_LINES)),
        ],
    },
    Rule {
        id: "function-size", kind: crate::Kind::Structure,
        about: "関数は 120 行まで。網羅的な match などは docs/exceptions.toml に理由を書く",
        check: size::function_size,
        breaks: &[
            |repo| repo.append("crates/sake/src/run.rs", &format!("fn long() {{\n{}}}", "    let _ = 0;\n".repeat(size::FUNCTION_LINES))),
            |repo| repo.edit(exceptions::EXCEPTIONS, |text| text.replace("location = \"crates/sake-cpu/src/exec/execute.rs#execute\"", "location = \"crates/sake-cpu/src/exec/execute.rs#other\"")),
        ],
    },
    Rule {
        id: "exceptions-ledger", kind: crate::Kind::Ledger,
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
        id: "no-local-allow", kind: crate::Kind::Structure,
        about: "その場で lint を黙らせない (allow / expect 属性を、cfg_attr の中にもマクロの中にも書かない)",
        check: lints::no_local_allow,
        breaks: &[
            |repo| repo.append(API_RS, &format!("{}(dead_code)]\nfn unused() {{}}", ["#[al", "low"].concat())),
            |repo| repo.append("crates/sake-cpu/src/lib.rs", &format!("{}(clippy::all)]", ["#![ex", "pect"].concat())),
            lints::conditional_allow, lints::allow_in_macro,
        ],
    },
    Rule {
        id: "escape-comments", kind: crate::Kind::Structure,
        about: "コメントに書いて実装を簡単にしない (escape-words.txt の語を書かない)",
        check: words::escape_comments,
        breaks: &[
            |repo| repo.append(VM_RS, &format!("// {}: MEM_RESET", words::native_word())),
            |repo| repo.append("guest/win.h", &format!("/* {} */", words::first_word())),
            |repo| repo.append("docs/architecture.md", &format!("この節は{}。", words::native_word())),
        ],
    },
    Rule {
        id: "no-skipped-tests", kind: crate::Kind::Structure,
        about: "試験を外す属性を書かない (走らない試験は合格に混ざる)",
        check: words::no_skipped_tests,
        breaks: &[|repo| repo.append("crates/sake/tests/headless.rs", &format!("#[test]\n#[{}]\nfn later() {{}}", words::skip_word()))],
    },
    apis::RULE,
    typed::RULE,
    codepage::RULE,
    names::RULE,
    Rule {
        id: "com-vtables", kind: crate::Kind::Ledger,
        about: "COM の仮想関数の表は SDK の順 (guest/ddraw.h) と同じ並びで、行の名前は表のインターフェイスのもので、全て com.rs の一覧にある",
        check: com::com_vtables,
        breaks: &[
            com::swapped,
            |repo| repo.edit(com::VTABLES_RS, |text| text.replacen("\"IDirectDrawSurface7::Flip\"", "\"IDirectDraw7::Flip\"", 1)),
            |repo| repo.edit(com::COM_RS, |text| text.replacen("    &super::ddraw::vtables::IDIRECTDRAWCLIPPER,\n", "", 1)),
            |repo| repo.edit(com::DDRAW_H, |text| text.replacen("METHOD(get_caps, DD *self", "METHOD(get_kaps, DD *self", 1)),
            |repo| repo.edit(com::VTABLES_RS, |text| text.replacen("        Slot::Api(api!(\"ddraw\", \"IDirectDrawClipper::SetClipList\", set_clip_list, 3)),\n", "", 1)),
        ],
    },
    Rule {
        id: "compat-titles", kind: crate::Kind::Structure,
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
        id: "ssa-validated", kind: crate::Kind::Ledger,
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
    evidence::PROOFS_RULE,
    Rule {
        id: "bench-hosts", kind: crate::Kind::Pin,
        about: "ネイティブと Node のホストが同じベンチの台本の駆動を入力の機器にし、台本の終わりで止め、両方で試す",
        check: evidence::bench_hosts,
        breaks: &[
            |repo| repo.edit(evidence::BENCH_HOSTS[1], |text| text.replace("bench.input(now)", "None::<InputEvent>.or(None)")),
            |repo| repo.edit(evidence::BENCH_HOSTS[0], |text| text.replace("bench.frame(&frame);", "")),
            |repo| repo.edit(evidence::BENCH_HOSTS[1], |text| text.replace("self.bench.as_ref().is_some_and(sake::host::bench::Driver::ended)", "false")),
            |repo| repo.edit("crates/sake-node/tests/node.rs", |text| text.replace("fn the_node_bench_driver_clicks_through_a_wait()", "fn other()")),
        ],
    },
    Rule {
        id: "golden-on-windows", kind: crate::Kind::Ledger,
        about: "guest/ の .golden はどれも、CI の Windows 実機のジョブが実機の出力と比べ、前面を確かめるゲストは先に入力を送ってから SetForegroundWindow を呼ぶ",
        check: evidence::golden_on_windows,
        breaks: &[
            |repo| repo.append("guest/other.golden", "x"),
            |repo| repo.append("scripts/ci/windows.sh", "guests=(headless)"),
            |repo| repo.append("scripts/ci/windows.sh", "declare -A options=()"),
            |repo| repo.edit("scripts/ci/windows.sh", |text| text.replacen(" x87", "", 1)),
            |repo| repo.edit("scripts/ci/windows.sh", |text| text.replace("[nls]=\"--codepage 1252\" ", "")),
            |repo| repo.edit(CI, |text| text.replace("run: scripts/ci/windows.sh", "run: true")),
            |repo| repo.edit(evidence::GUEST_BIN, |text| text.replace("(\"tls.exe\", sake_testkit::TLS)", "(\"tls.dat\", sake_testkit::TLS)")),
            |repo| repo.edit("guest/track.c", |text| text.replace("    line(\"last_input\", take_last_input());\n", "")),
        ],
    },
];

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
