//! 契約の規則 (`contracts`) の sake の設定: 範囲、台帳、壊し方。解析は kome と共有する
//! kome-contract (開発のときだけの crate) が行う。

use std::collections::BTreeSet;

pub use kome_contract::facts;
use kome_contract::{Demands, Frames, Setting, check_all};

use syn::spanned::Spanned;

use crate::{Repo, Report};

/// 契約の書き方 (docs/contracts.md)。
pub(crate) const CONTRACTS_MD: &str = "docs/contracts.md";
/// 不変条件の台帳。
const LEDGER: &str = "docs/invariants.toml";

/// 契約を求める範囲: 製品の crate。試験・検査・計測・lint の crate は外す。
pub(crate) const SCOPE: &[&str] = &[
    "crates/sake/src/",
    "crates/sake-arm64/src/",
    "crates/sake-cli/src/",
    "crates/sake-cpu/src/",
    "crates/sake-crt/src/",
    "crates/sake-files/src/",
    "crates/sake-process/src/",
    "crates/sake-guestmem/src/",
    "crates/sake-host-fake/src/",
    "crates/sake-host-native/src/",
    "crates/sake-isa/src/",
    "crates/sake-jit/src/",
    "crates/sake-linux/src/",
    "crates/sake-mac/src/",
    "crates/sake-macho/src/",
    "crates/sake-mpeg1/src/",
    "crates/sake-node/src/",
    "crates/sake-ordered/src/",
    "crates/sake-ssa/src/",
    "crates/sake-wasm/src/",
    "crates/sake-wasmi/src/",
    "crates/sake-win16/src/",
    "crates/sake-win64/src/",
    "crates/sake-x64/src/",
];

/// 標準の対応表・集合と同じ名前の型を持つ crate。
const TABLES: &str = "crates/sake-ordered/src/";

/// 範囲の中の、試験と証明でないファイル。
pub(crate) fn scope(repo: &Repo) -> Vec<(&str, &str)> {
    SCOPE
        .iter()
        .flat_map(|prefix| repo.under(prefix, ".rs"))
        .filter(|(path, _)| !path.ends_with("/tests.rs") && !path.ends_with("/proofs.rs") && !path.contains("/proofs/"))
        .collect()
}

/// 規則 `contracts`: 範囲の全ての関数が契約を持ち、契約が本体と食い違わない。
pub(crate) fn contracts(repo: &Repo, report: &mut Report) {
    shared(repo, report);
    if !repo.has(CONTRACTS_MD) {
        report.add(CONTRACTS_MD, 1, "契約の書き方の文書が無い");
    }
    listed(repo, report);
    let demands = Demands { invariant_owners: &[], ordered_owners: &[] };
    let frames = BTreeSet::new();
    let setting = Setting { ledger: LEDGER, verus: "", tests: crate::scope::TESTS_TXT, demands, frames: Frames { owners: &[], methods: &frames }, library: kome_contract::KOME_LIBRARY };
    // 標準と同じ名前の型 (sake-ordered の `BTreeMap`) は、使う側では標準の型として読む (どのメソッドが受け手を変えるかを解析が
    // 知っている)。一緒に読むと、その `get_mut` や `first_key_value` が他の型の同じ名前のメソッドの呼び先と取り違えられる。
    let (tables, others): (Vec<_>, Vec<_>) = scope(repo).into_iter().partition(|(path, _)| path.starts_with(TABLES));
    check_all(repo, &others, &setting, report);
    check_all(repo, &tables, &setting, report);
}

/// Flux で検査する crate (製品の crate) は全て契約の範囲にある (新しい crate を [`SCOPE`] に足し忘れると、契約・篩型・
/// 互換設定の規則がどれも見ない)。計測器 (sake-meter) は篩型だけを求める。
fn listed(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let sources = path.replacen("Cargo.toml", "src/", 1);
        let known = SCOPE.contains(&sources.as_str()) || crate::flux_sigs::EXTRA.contains(&sources.as_str());
        if text.contains("[package.metadata.flux]") && !known {
            report.add(path, 1, "Flux で検査する crate が契約の範囲 (sake-lint の contract.rs の SCOPE) に無い");
        }
    }
}

/// この設定のファイル。
const CONTRACT_RS: &str = "crates/sake-lint/src/contract.rs";

/// 解析は kome と共有する kome-contract だけが持つ (sake-lint に写しを持たない。写しは kome の直しと
/// 食い違う)。sake-lint のどのファイルも解析の型 (`Funcs`・`Flow`・`Evidence`) を作らず、この設定は
/// kome-contract の `check_all` を呼ぶ。
fn shared(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake-lint/src/", ".rs") {
        let Ok(file) = report.parsed(text) else { continue };
        for item in &file.items {
            let name = if let syn::Item::Struct(item) = item {
                Some(item.ident.to_string())
            } else if let syn::Item::Fn(item) = item {
                Some(item.sig.ident.to_string())
            } else {
                None
            };
            if let Some(name) = name.filter(|name| ["Funcs", "Flow", "Evidence", "check_all", "check_func"].contains(&name.as_str())) {
                report.add(path, item.span().start().line, format!("`{name}`: 契約の解析は kome-contract が持つ (sake-lint に写さない)"));
            }
        }
    }
    let facts = crate::syntax::facts(CONTRACT_RS, repo.text(CONTRACT_RS), report);
    let calls = facts.is_some_and(|facts| facts.calls.contains("check_all") && facts.paths.iter().any(|(_, path)| path == "kome_contract::check_all"));
    if !calls {
        report.add(CONTRACT_RS, 1, "契約の規則が kome-contract の check_all を呼ばない");
    }
    // sake の関数が kome の操作を呼ぶ所は、kome の契約 (拒む・失敗・変える) から読む。渡さなければ kome の
    // 操作の失敗を全て「書いた後の失敗」と見て、契約が本体と食い違う所を見落とすか咎め違える。
    if !repo.text(CONTRACT_RS).contains(&["library: kome_contract::", "KOME_LIBRARY"].concat()) {
        report.add(CONTRACT_RS, 1, "契約の解析に kome の契約 (kome_contract::KOME_LIBRARY) を呼び先として渡していない");
    }
}

/// 自己試験: 解析の写しを sake-lint に戻す。
fn copied_analysis(repo: &mut Repo) {
    repo.append("crates/sake-lint/src/contract_copy.rs", "pub struct Funcs { pub funcs: Vec<u32> }\n");
}

/// 自己試験: 共有の解析を呼ばず、自分の検査を呼ぶ。
fn own_check(repo: &mut Repo) {
    repo.edit(CONTRACT_RS, |text| text.replace("    check_all(repo, ", "    own_all(repo, "));
}

/// 自己試験: kome の契約を呼び先として渡さない。
fn no_library(repo: &mut Repo) {
    repo.edit(CONTRACT_RS, |text| text.replacen(&["library: kome_contract::", "KOME_LIBRARY"].concat(), "library: &[]", 1));
}

/// 規則 contracts が検出しなければならない壊し方。
pub const BREAKS: &[fn(&mut Repo)] = &[
        copied_analysis,
        no_library,
        own_check,
        // 製品の crate を足して、範囲に足し忘れる。
        |repo| repo.append("crates/sake-fresh/Cargo.toml", "[package]\nname = \"sake-fresh\"\n\n[package.metadata.flux]\nenabled = true"),
        // 49 個ある名前の試験を、名前だけで指す (どの試験が確かめるか決まらない)。
        |repo| repo.edit("crates/sake/src/win/kernel32/mutex.rs", |text| text.replacen("@test(sake::guests mutex::the_default_host_matches_windows)", "@test(the_default_host_matches_windows)", 1)),
        // 無い試験の識別で指す (binary が違う)。
        |repo| repo.edit("crates/sake/src/win/kernel32/mutex.rs", |text| text.replacen("@test(sake::guests mutex::the_default_host_matches_windows)", "@test(sake::heap mutex::the_default_host_matches_windows)", 1)),
        // 一覧に無いファイルに、契約の無い関数を足す。
        |repo| repo.append("crates/sake-cpu/src/fresh.rs", "/// 足す。\nfn plus(a: u32) -> u32 { a }"),
        // 書き込むのに「変える」が「なし」の契約。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 数える。\n///\n/// # 契約\n/// - 後: 一つ増える\n/// - 変える: なし\nfn count(n: &mut u32) { *n = n.wrapping_add(1); }"),
        // 書いた後で失敗するのに「何も変えない」と言う契約。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 置く。\n///\n/// # 契約\n/// - 拒む: 0 なら失敗\n/// - 後: 置いた\n/// - 変える: n\n/// - 失敗: 何も変えない\nfn put(n: &mut u32, v: u32) -> Result<(), ()> { *n = v; if v == 0 { return Err(()); } Ok(()) }"),
        // 実在しない試験を証拠にする。
        |repo| repo.append("crates/sake-cpu/src/alu.rs", "/// 同じ。\n///\n/// # 契約\n/// - 後: 同じ値 @test(no_such_test_anywhere)\npub fn same(a: u32) -> u32 { a }"),
        // 同じ名前の型が crate ごとにある (sake-cpu と sake-ssa の `Regs`)。他の crate の型の欄を挙げる。
        |repo| repo.append("crates/sake-ssa/src/lift.rs", "impl Regs {\n    /// 消す。\n    ///\n    /// # 契約\n    /// - 後: 0\n    /// - 変える: self.eax\n    fn wipe(&mut self) { self.regs = [Value(0); 8]; }\n}"),
        // 篩型の仕様 (`flux_rs::spec`) を消したのに @flux を残す。
        |repo| repo.edit("crates/sake-cpu/src/state.rs", |text| text.replacen("    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32})]\n", "", 1)),
        // 共有の参照の欄 (`&[u8]`) は書き換えられないのに「変える」に挙げる。
    |repo| repo.append("crates/sake-cpu/src/alu.rs", "struct Peek<'a> { bytes: &'a [u8], at: usize }\nimpl Peek<'_> {\n    /// 進める。\n    ///\n    /// # 契約\n    /// - 後: 一つ進む\n    /// - 変える: self.at, self.bytes\n    fn step(&mut self) -> u8 { let byte = self.bytes.get(self.at).copied().unwrap_or(0); self.at = self.at.wrapping_add(1); byte }\n}"),
    // `get_or_insert` で入れて貸す関数の「変える」から、貸す先を外す。
    |repo| repo.edit("crates/sake-cpu/src/exec/x87.rs", |text| text.replacen("    /// - 変える: self.fpu\n", "", 1)),
    // 貸す呼び出しの結果 (`self.fpu().pop()`) を変える関数の「変える」から、貸す先を外す。
    |repo| repo.edit("crates/sake-cpu/src/exec/x87.rs", |text| text.replacen("/// - 変える: raised.c1, raised.flags, self.fpu, self.next\n", "/// - 変える: raised.c1, raised.flags, self.next\n", 1)),
    // 書き換えられる指し先 (`out.as_mut_ptr()`) を外の関数へ渡すのに、「変える」から外す。
    |repo| repo.edit("crates/sake-node/src/imports.rs", |text| text.replacen("/// - 変える: out\n", "", 1)),
    // 範囲の外の crate の型 (`&mut TypeSection`) のメソッドを呼ぶのに、「変える」から外す。
    |repo| repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replacen("/// - 変える: types\n", "", 1)),
    // 範囲の中の trait の実装が、閉包の引数 (`get_mut(..).is_some_and(|bytes| ..)`) を通して、宣言の
    // 「変える」に無い場所を書く。
    |repo| repo.edit("crates/sake-guestmem/src/region.rs", |text| text.replacen("    fn read(&self, at: u64, out: &mut [u8]) -> bool {\n", "    fn read(&mut self, at: u64, out: &mut [u8]) -> bool {\n        let _ = self.bytes.get_mut(0..0).is_some_and(|bytes| { bytes.fill(0); true });\n", 1)),
    // `RefCell::try_borrow_mut` で借りて書く関数 (内側の可変性) の「変える」から、借りた入れ物を外す。
    |repo| repo.edit("crates/sake-wasmi/src/machine.rs", |text| text.replacen("    /// - 変える: self.shared\n    /// - 失敗: 変えうる self.shared — 借りるだけで、範囲が無ければ", "    /// - 失敗: 何も変えない — 借りるだけで、範囲が無ければ", 1)),
    // 組への代入 `(self.engine, ..) = (..)` で書く欄を「変える」から外す。
    |repo| repo.edit("crates/sake-wasmi/src/machine.rs", |text| text.replacen("/// - 変える: self.engine, self.linker, self.memory, ", "/// - 変える: self.linker, self.memory, ", 1)),
    // 範囲の外の crate から `use` した型 (`wasmi::Memory`) を、範囲の中の同じ名前の型 (`sake::Memory`) と
    // 取り違えると、そのメソッドを呼んでも変えると数えない。
    |repo| repo.edit("crates/sake-wasmi/src/machine.rs", |text| text.replacen("        for slot in self.linked.drain(..) {\n", "        let _ = self.memory.ty(&shared.store);\n        for slot in self.linked.drain(..) {\n", 1)),
    // 標準ライブラリの型のメソッド (`Vec::get`) を、範囲の中の同じ名前の `&mut self` のメソッドと取り違えて
    // 書き込みと数えると、読むだけの欄を「変える」に書いても古いと言えない。
    |repo| repo.edit("crates/sake-ssa/src/eval.rs", |text| text.replacen("/// - 変える: self.cursor, self.values\n", "/// - 変える: self.cursor, self.loaded, self.values\n", 1)),
    // `Box<Inner>` の欄のメソッドは中の型 (`Inner`) のメソッドである。それを読まずに「変える」から外す。
    |repo| repo.edit("crates/sake/src/session.rs", |text| text.replacen("    /// - 変える: self.inner\n    /// - 失敗: 何も変えない @test(inputs_are_refused_when_full_or_backwards)\n", "    /// - 失敗: 何も変えない @test(inputs_are_refused_when_full_or_backwards)\n", 1)),
    // 欄の欄 (`self.shadow.regs.get(..)`) の型を見ずに、名前の同じ `&mut self` のメソッドと取り違えると、読むだけの
    // 欄を「変える」に書いても古いと言えない。
    |repo| repo.edit("crates/sake-wasm/src/emit.rs", |text| text.replacen("    /// - 変える: self.code\n    fn next_reg(", "    /// - 変える: self.code, self.shadow\n    fn next_reg(", 1)),
    // `Box<[u8]>` の `get` (切れ端のメソッド) は読むだけである。
    |repo| repo.edit("crates/sake/src/svc/audio.rs", |text| text.replacen("/// - 変える: out, self.len, self.read, self.underrun\n", "/// - 変える: out, self.bytes, self.len, self.read, self.underrun\n", 1)),
    // 取り出す前に書いてから、何も取り出さずに `None` で抜ける。
    |repo| repo.edit("crates/sake/src/host/input.rs", |text| text.replacen("        let (due, _) = self.0.front()?;", "        self.0.make_contiguous();\n        let (due, _) = self.0.front()?;", 1)),
    // `&mut` で受け取る引数へ欄 (`Memory::new(env.kernel, process, env.backings)`) を渡すのに、「変える」から外す。
    |repo| repo.edit("crates/sake/src/win/calls.rs", |text| text.replacen("    /// - 変える: env, self\n    /// - 失敗: 変えうる env, self — バッファへ書いた後で止まる", "    /// - 変える: self\n    /// - 失敗: 変えうる self — バッファへ書いた後で止まる", 1)),
    // ホストのファイルを書く (`std::fs::write`) のに、「変える」から `外のファイル` を外す。
    |repo| repo.edit("crates/sake-cli/src/main.rs", |text| text.replacen("/// - 変える: 外のファイル\n/// - 失敗: 変えうる 外のファイル — 書く途中で", "/// - 失敗: 何も変えない — 書く途中で", 1)),
    // 標準の入れ物の `remove` の前に書いてから、何も消さずに `None` で抜ける。
    |repo| repo.edit("crates/sake/src/win/gdi32/mod.rs", |text| text.replacen("        let object = self.objects.remove(&handle)?;\n", "        self.objects.retain(|_, _| true);\n        let object = self.objects.remove(&handle)?;\n", 1)),
    // 欄へ代入してから失敗で抜ける (ローカル変数への書き込みを数えないことが、欄への代入を見逃さない)。
    |repo| repo.edit("crates/sake/src/win/handles.rs", |text| text.replacen("        let index = Handles::index(handle)?;\n        // 開いている", "        self.free = Vec::new();\n        let index = Handles::index(handle)?;\n        // 開いている", 1)),
    // 開いたファイル (`File`) を持つ欄から取り出して書く (`write_all`) のに、「変える」に `外のファイル` が無い。
    |repo| repo.edit("crates/sake-host-native/src/lib.rs", |text| text.replacen("BTreeMap<FileToken, disk::Disk>", "BTreeMap<FileToken, std::fs::File>", 1).replacen(".write(*offset, data.bytes())?", ".write_all(data.bytes())?", 1)),
    // 開き方 (`OpenOptions`) の `open` で作る・切り詰めるのに、「変える」から `外のファイル` を外す。
    |repo| repo.edit("crates/sake-host-native/src/lib.rs", |text| text.replacen("    /// - 変える: self.next_token, self.open, 外のファイル\n    /// - 失敗: 変えうる 外のファイル — 作るか", "    /// - 変える: self.next_token, self.open\n    /// - 失敗: 何も変えない — 作るか", 1)),
    // 範囲の中の trait の実装が自分の契約を書いたなら、それも確かめる (宣言の「変える」の内でも、実装の「変える」から外せば誤り)。
    |repo| repo.edit("crates/sake/src/trace/recorder.rs", |text| text.replacen("`Close` を記録の終わりに足す @test(any_recorded_run_replays_the_same)\n    /// - 変える: self.events, self.host\n", "`Close` を記録の終わりに足す @test(any_recorded_run_replays_the_same)\n    /// - 変える: self.host\n", 1)),
    // 標準の `Instant` の `elapsed` は読むだけである (書き込みと数えると、「変える」に書いても古いと言えない)。
    |repo| repo.edit("crates/sake-host-native/src/lib.rs", |text| text.replacen("仮想なら仮想の時刻 @test(the_virtual_clock_moves_only_with_steps_and_sleeps)\n    fn elapsed(&self)", "仮想なら仮想の時刻 @test(the_virtual_clock_moves_only_with_steps_and_sleeps)\n    /// - 変える: self.time\n    fn elapsed(&self)", 1)),
    // 必ず `return` で抜けない枝の書き込みは、その後の失敗の経路へ続く。
    |repo| repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("        let code = queue.quit()?;\n", "        if remove {\n            queue.changes = Changes::new();\n        }\n        let code = queue.quit()?;\n", 1)),
    // `iter_mut()` から取り出した要素 (`min_by_key`) のメソッドは、入れ物の欄を書く。
    |repo| repo.edit("crates/sake/src/win/user32/timers.rs", |text| text.replacen("`remove` なら期限を進め、他は見た時刻を覚える @test(taking_follows_the_windows_order) @test(sake::guests timerorder::the_default_host_matches_windows)\n    /// - 変える: self.timers\n", "`remove` なら期限を進め、他は見た時刻を覚える @test(taking_follows_the_windows_order) @test(sake::guests timerorder::the_default_host_matches_windows)\n", 1)),
    // 書いてから、標準の入れ物の `remove` の結果 (無ければ `None`) をそのまま返す。
    |repo| repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("                return queue.remove_posted(at);\n", "                queue.posted.make_contiguous();\n                return queue.remove_posted(at);\n", 1)),
    // 書いてから `a.or_else(|| b)` の失敗で抜ける。
    |repo| repo.edit("crates/sake/src/win/user32/mod.rs", |text| text.replacen("        self.take_posted(thread, filter, remove, now).or_else(", "        self.timers.shrink_to_fit();\n        self.take_posted(thread, filter, remove, now).or_else(", 1)),
    // 書き換えられる参照を返す関数 (`clipper_mut(ctx.dll_mut(), ..)`) を通した代入は、その関数の「変える」の欄 (`ctx`) を書く。
    |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("/// - 変える: ctx\n/// - 失敗: 何も変えない\n///\n/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)\n#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]\npub(super) fn set_hwnd(", "/// - 変える: なし\n/// - 失敗: 何も変えない\n///\n/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)\n#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]\npub(super) fn set_hwnd(", 1)),
    // 貸すだけの関数の呼び出しは、それ自身では書かない (確かめるだけなら「変える」に書くと古い)。
    |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("/// - 変える: なし\n/// - 失敗: 何も変えない\n///\n/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)\n#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]\npub(super) fn initialize_clipper(", "/// - 変える: ctx\n/// - 失敗: 何も変えない\n///\n/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)\n#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]\npub(super) fn initialize_clipper(", 1)),
    // 貸す関数の結果を束ねた変数を通して書いてから、失敗で抜ける。
    |repo| repo.edit("crates/sake/src/win/ddraw/life.rs", |text| text.replacen("    device.loose = device.loose.checked_add(1)", "    device.loose = 0;\n    device.loose = device.loose.checked_add(1)", 1)),
    // `Option::get_or_insert` は、貸す関数の外では空きを埋める書き込みである。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("の「無い」の fault を返す\n    /// - 変える: self.broken\n", "の「無い」の fault を返す\n    /// - 変える: なし\n", 1)),
    // 共有の参照の欄 (`kernel: &'a Kernel`) の上のメソッドは書かない (「変える」に挙げると古い)。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.region\n", "確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.kernel, self.region\n", 1)),
    // 借りた trait object の欄 (`region: &'a mut dyn Region`) の `&mut self` のメソッドは、その欄を書く。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.region\n", "確かめるか読むか書いた\n    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal\n", 1)),
    // `&mut` で受け取った引数を返す値の欄へ入れるのは、呼んだ側へ貸すこと (「変える」に要る)。
    |repo| repo.edit("crates/sake/src/mem.rs", |text| text.replacen("    /// - 変える: backings, region\n    pub fn new(kernel", "    /// - 変える: region\n    pub fn new(kernel", 1)),
    // 初めて使うときに `get_or_insert_with` で作る欄も、「変える」に要る。
    |repo| repo.edit("crates/sake-wasm/src/dispatch/split.rs", |text| text.replace("bus, meter, self.heads, self.shelf, self.sync", "bus, meter, self.shelf, self.sync")),
    // 範囲の外の trait で縛った型の引数 (`meter: &mut R`、`R: Meter`) の上のメソッドは、その引数を変えうる。
    |repo| repo.edit("crates/sake-wasm/src/dispatch/stages.rs", |text| text.replacen("/// - 変える: bus, coverage, cpu.fpu, cpu.regs, cpu.sse, meter, stats.interpreted, steps\n", "/// - 変える: bus, coverage, cpu.fpu, cpu.regs, cpu.sse, stats.interpreted, steps\n", 1)),
    // 文書を消す。
        |repo| repo.remove(CONTRACTS_MD),
];
