//! 証拠の表: Kani の証明の一覧 (docs/proofs.tsv) と、Windows 実機と比べるゲストの一覧。

use std::collections::BTreeSet;

use crate::guests::GUESTS_TOML;
use crate::{Repo, Report, Rule};

/// Kani の証明。
pub(crate) const PROOFS_RS: &str = "crates/sake-cpu/src/proofs.rs";
/// 証明の検証条件と範囲の表。
pub(crate) const PROOFS_TSV: &str = "docs/proofs.tsv";

/// 規則 golden-on-windows と、それが検出しなければならない壊し方。
pub(crate) const GOLDEN_RULE: Rule = Rule {
    id: "golden-on-windows", kind: crate::Kind::Ledger,
    about: "guest/ の .golden はどれも guest/guests.toml で golden = true で、CI の Windows 実機のジョブが実機の出力と比べ、前面を確かめるゲストは先に入力を送ってから、SetForegroundWindow を呼ぶか前面のスレッドを GetGUIThreadInfo で問う",
    check: golden_on_windows,
    breaks: &[
        |repo| repo.append("guest/other.golden", "x"),
        |repo| repo.edit(crate::guests::GUESTS_TOML, |text| text.replacen("golden = true\n", "", 1)),
        |repo| repo.append(crate::guests::GUESTS_TOML, "[[guest]]\nname = \"dllbase\"\nabout = \"x\"\ngolden = true"),
        |repo| repo.edit(GUESTS_SH, |text| text.replace("\"$2\" \"$out\" \"${names[@]}\"", "--list \"$out\" ALL")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("list_guests ALL --list", "list_guests ALL --near")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("else failed=1; fi", "fi")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("\nif [ \"${#differed[@]}\" -gt 0 ]; then failed=1; fi\n", "\n")),
        |repo| repo.edit(crate::guests::GUESTS_TOML, |text| text.replace("name = \"nls\"\nabout = \"地域の情報のゲスト (`guest/nls.c`)。\"\ngolden = true\ncodepage = 1252\n", "name = \"nls\"\nabout = \"地域の情報のゲスト (`guest/nls.c`)。\"\ngolden = true\ncodepage = 932\n")),
        |repo| repo.edit(crate::rules::CI, |text| text.replace("run: scripts/ci/windows.sh", "run: true")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("! python -B scripts/ci/timer_resolution.py", "false")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace(" || python -B scripts/ci/timer_resolution.py --after", "")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("then run_native_timed", "then run_native")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("        settle_ime \"$name\"\n", "")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("        python -B scripts/ci/ime_status.py show\n", "        true\n")),
        |repo| repo.edit("guest/keyboard.c", |text| text.replace("            keys[i] &= 0x80;\n", "")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("name = \"spi400\"$/!s", "name = \"gui\"$/!s")),
        |repo| repo.edit("guest/heapcreate.golden", |text| format!("{text}{IME_SHOWN}\n")),
        |repo| repo.edit(GUESTS_SH, |text| text.replace("|waitcycle)", ")")),
        |repo| repo.edit(SAKE_WINDOWS_SH, |text| text.replace("run_on_sake 0 1 \"${alone[@]}\" || failed=1\n", "")),
        |repo| repo.edit(GUESTS_SH, |text| text.replace("export PYTHONUTF8=1\n", "")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("windows-guests.sh\"\n", "windows-guests.sh\"\ncargo build -q --release -p sake-cli &\n")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("left=()\n    wait\n", "left=()\n")),
        |repo| repo.edit(SAKE_WINDOWS_SH, |text| text.replace("local root=\"target/sake-guest-$worker\"", "local root=\"$out\"")),
        |repo| repo.edit(SAKE_WINDOWS_SH, |text| text.replace(" --measured-font-list", "")),
        |repo| repo.edit(GUEST_BIN, |text| text.replace("put(BUILT, &format!(\"{}.exe\", guest.name), dir)?;", "")),
        |repo| repo.edit("guest/track.c", |text| text.replace("    line(\"last_input\", take_last_input());\n", "")),
        |repo| repo.edit("guest/threadinfo.c", |text| text.replace("    put_hex(take_last_input());\n", "")),
        |repo| repo.edit("guest/inputstate.c", |text| text.replace("    take_last_input();\n", "")),
        |repo| repo.edit("guest/inputextra.c", |text| text.replace("    SetForegroundWindow(win);\n", "")),
        |repo| repo.edit("guest/threadinfo.c", |text| text.replace("    put_hex((DWORD)SetForegroundWindow(tree[LONE]));\n", "")),
    ],
};

/// 証明の範囲と照合の自己試験。
pub(crate) const PROOFS_RULE: Rule = Rule {
    id: "proofs-listed",
    kind: crate::Kind::Ledger,
    about: "Kani の証明とゲストの C の証明 (CBMC) が docs/proofs.tsv (検証条件と範囲) と一致し、Rust の証明の #[kani::unwind] が表の展開の上限と同じで、証明のモジュールの宣言が一つ",
    check: proofs_listed,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/gdi32/proofs.rs", "#[kani::proof]\nfn unlisted_gdi_proof() {}"),
        |repo| repo.append(PROOFS_RS, "#[kani::proof]\nfn another() {}"),
        |repo| repo.append("guest/crt/proofs/kernelbase.c", "/* cbmc::proof */\nvoid unlisted_c_proof(void) {\n}\n"),
        |repo| repo.edit("guest/crt/proofs/kernelbase.c", |text| text.replacen("void kernelbase_last_error(void) {", "void kernelbase_last_error(int broken) {", 1)),
        |repo| repo.edit("crates/sake/src/win/kernel32/calendar/proofs.rs", |text| text.replacen("#[kani::proof]\n#[kani::unwind(3)]\nfn calendar_text_ascii", "#[kani::proof]\nfn calendar_text_ascii", 1)),
        |repo| repo.edit("crates/sake/src/win/kernel32/calendar/proofs.rs", |text| text.replacen("#[kani::unwind(3)]\nfn calendar_text_ascii", "#[kani::unwind(2)]\nfn calendar_text_ascii", 1)),
        |repo| repo.edit(PROOFS_TSV, |text| {
            let row = text.lines().find(|line| line.starts_with("calendar_text_ascii\t")).unwrap_or("").replacen("\t3\t", "\t1\t", 1);
            format!("{text}{row}\n")
        }),
        |repo| repo.edit(PROOFS_TSV, |text| text.lines().skip(1).flat_map(|line| [line, "
"]).collect()),
        // マージで両方の宣言を残したもの (Kani のときだけコンパイルが通らない)。
        |repo| repo.append("crates/sake/src/win/user32/moving.rs", "#[cfg(kani)]\nmod proofs;"),
        // マージで宣言を落としたもの (Kani が証明を一つも見ない)。
        |repo| repo.edit("crates/sake/src/win/user32/place.rs", |text| text.replace("mod proofs;", "")),
    ],
};

/// 証明のモジュールの宣言か (見える範囲は `mod proofs;`・`pub(super) mod proofs;`・`pub(crate) mod proofs;` のどれでもよい)。
fn declares_proofs(line: &str) -> bool {
    line == "mod proofs;" || line.starts_with("pub(") && line.ends_with(") mod proofs;")
}

/// 全ての証明が表にあり、表の全ての行が証明を指す。
pub(crate) fn proofs_listed(repo: &Repo, report: &mut Report) {
    let mut proofs = BTreeSet::new();
    // Rust の証明の展開の上限 (`#[kani::unwind(N)]`): 無いと cargo kani は輪を際限なく展開し、CI の 300 秒を超える。
    let mut unwinds: Vec<(&str, usize, String, Option<String>)> = Vec::new();
    for (path, text) in repo.under("crates/", "/proofs.rs") {
        let mut marked = false;
        let mut unwind = None;
        for (at, line) in text.lines().enumerate() {
            if line.trim() == "#[kani::proof]" {
                marked = true;
                unwind = None;
            } else if marked && let Some(bound) = line.trim().strip_prefix("#[kani::unwind(").and_then(|rest| rest.strip_suffix(")]")) {
                unwind = Some(bound.to_owned());
            } else if marked && let Some(rest) = line.strip_prefix("fn ") {
                let name = rest.split('(').next().unwrap_or("");
                if !proofs.insert(name.to_owned()) {
                    report.add(path, 1, format!("証明の名前が重複している: {name}"));
                }
                unwinds.push((path, at.saturating_add(1), name.to_owned(), unwind.take()));
                marked = false;
            }
        }
    }
    // 証明のモジュールは cfg(kani) の中なので、二重の宣言はふつうのビルドでは見えない。
    for (path, text) in repo.under("crates/", ".rs") {
        for (at, _) in text.lines().enumerate().filter(|(_, line)| declares_proofs(line)).skip(1) {
            report.add(path, at.saturating_add(1), "`mod proofs;` が二つある (Kani のビルドが通らない)");
        }
    }
    // どのファイルも宣言していない証明は、コンパイルもされず Kani が確かめない。
    for (path, _) in repo.under("crates/", "/proofs.rs") {
        let folder = path.trim_end_matches("/proofs.rs");
        let parents = [format!("{folder}.rs"), format!("{folder}/mod.rs"), format!("{folder}/lib.rs"), format!("{folder}/main.rs")];
        if !parents.iter().any(|parent| repo.text(parent).lines().any(declares_proofs)) {
            report.add(path, 1, "`mod proofs;` で宣言するファイルが無い (Kani が確かめない)");
        }
    }
    // ゲストの C の証明 (CBMC、scripts/ci/kani.py が動かす): `/* cbmc::proof */` の次の行の `void 名前(void) {`。
    for (path, text) in repo.under("guest/crt/proofs/", ".c") {
        let mut marked = false;
        for line in text.lines() {
            if line == "/* cbmc::proof */" {
                marked = true;
            } else if marked {
                match line.strip_prefix("void ").and_then(|rest| rest.strip_suffix("(void) {")) {
                    Some(name) if proofs.insert(name.to_owned()) => {}
                    Some(name) => report.add(path, 1, format!("証明の名前が重複している: {name}")),
                    None => report.add(path, 1, "cbmc::proof の次の行が `void 名前(void) {` でない"),
                }
                marked = false;
            }
        }
    }
    let rows: Vec<(&str, &str)> = repo
        .text(PROOFS_TSV)
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let mut columns = line.split('\t');
            (columns.next().unwrap_or(""), columns.next().unwrap_or(""))
        })
        .collect();
    let mut listed: BTreeSet<String> = BTreeSet::new();
    // 同じ証明の二つの行 (マージで両方の行を残したもの) は、どちらの展開の上限が正しいか決まらない。
    for (name, _) in &rows {
        if !listed.insert((*name).to_owned()) {
            report.add(PROOFS_TSV, 1, format!("証明 {name} の行が二つある"));
        }
    }
    for (path, at, name, unwind) in &unwinds {
        let Some((_, bound)) = rows.iter().find(|(listed, _)| listed == name) else { continue };
        match unwind {
            None => report.add(path, *at, format!("証明 {name} に #[kani::unwind({bound})] が無い (無いと輪を際限なく展開する)")),
            Some(unwind) if unwind != bound => report.add(path, *at, format!("証明 {name} の #[kani::unwind({unwind})] が docs/proofs.tsv の展開の上限 {bound} と違う")),
            Some(_) => {}
        }
    }
    if proofs.is_empty() {
        report.add(PROOFS_RS, 1, "証明が一つも無い");
    }
    for name in proofs.difference(&listed) {
        report.add(PROOFS_TSV, 1, format!("証明 {name} の検証条件と範囲が無い"));
    }
    for name in listed.difference(&proofs) {
        report.add(PROOFS_TSV, 1, format!("{name} という証明は無い"));
    }
}

const WINDOWS_SH: &str = "scripts/ci/windows.sh";
/// sake の実ホストの比較。
const SAKE_WINDOWS_SH: &str = "scripts/ci/sake-windows.sh";
/// 二つの比較が読み込む手順。
const GUESTS_SH: &str = "scripts/ci/windows-guests.sh";

/// 全ての golden が Windows 実機の比較の一覧 (guest/guests.toml の golden) にある。
pub(crate) fn golden_on_windows(repo: &Repo, report: &mut Report) {
    if !repo.text(crate::rules::CI).contains(&format!("run: {WINDOWS_SH}")) {
        report.add(crate::rules::CI, 1, format!("CI の Windows のジョブが {WINDOWS_SH} を走らせていない"));
    }
    if let Some((path, call)) = LIST_CALLS.iter().find(|(path, call)| !repo.text(path).contains(*call)) {
        report.add(path, 1, format!("実機で動かすゲストの一覧の手順 {call:?} が無い (全件は一覧の順に動かし、選んだゲストが記録と違えば記録の順で確かめ直す)"));
    }
    if !repo.text(GUESTS_SH).lines().any(|line| line == "export PYTHONUTF8=1") {
        report.add(GUESTS_SH, 1, "Windows の Python が標準出力を UTF-8 で書かない (既定の 1252 では日本語の行で落ちる)");
    }
    if !TIMER_CALLS.iter().all(|call| repo.text(WINDOWS_SH).contains(call)) {
        report.add(WINDOWS_SH, 1, "timeBeginPeriod を呼ぶゲストの測りの前と、記録と違った測りの直後に、時計の割り込みが既定の間隔であることを確かめていない (他のプロセスが細かくしている間は既定の分解能を測れない)");
    }
    if repo.text(WINDOWS_SH).lines().any(|line| line.ends_with(" &") && line != FIRST_INPUTS) || !repo.text(WINDOWS_SH).contains(FIRST_WAITED) || !SEPARATE.iter().all(|step| repo.text(SAKE_WINDOWS_SH).contains(step)) {
        report.add(SAKE_WINDOWS_SH, 1, format!("並べて動かす sake の組が自分の写し (C:\\) を持たないか、実機の比較の後ろで他のものを走らせる: {SEPARATE:?}"));
    }
    if !repo.text(SAKE_WINDOWS_SH).contains(MEASURED_LIST) {
        report.add(SAKE_WINDOWS_SH, 1, format!("sake の実ホストの書体の一覧が、比べる記録と同じ実機で測ったものでない: {MEASURED_LIST:?}"));
    }
    let guests = crate::guests::listed(repo, report);
    let goldens: Vec<&str> = repo.under("guest/", ".golden").map(|(path, _)| path).collect();
    if goldens.is_empty() {
        report.add("guest", 1, "Windows 実機の出力 (*.golden) が一つも無い");
    }
    for golden in goldens {
        let name = golden.strip_prefix("guest/").and_then(|name| name.strip_suffix(".golden")).unwrap_or(golden);
        if !guests.iter().any(|(_, guest)| guest.golden && guest.name == name) {
            report.add(golden, 1, format!("{GUESTS_TOML} で golden = true でなく、実機の出力と比べていない"));
        }
    }
    for (at, guest) in &guests {
        if guest.golden && !repo.has(&format!("guest/{}.golden", guest.name)) {
            report.add(GUESTS_TOML, *at, format!("golden = true なのに guest/{}.golden が無い", guest.name));
        }
    }
    for name in TRANSLATED_RS.iter().flat_map(|path| western_scenarios(repo.text(path))) {
        if !guests.iter().any(|(_, guest)| guest.name == name && guest.codepage.is_none_or(|page| page == 1252)) {
            report.add(GUESTS_TOML, 1, format!("{name} は cargo test で 1252 の設定で動かすが、sake (実ホスト) を他のコードページで動かす"));
        }
    }
    // Windows 実機 (CI) は、前の実行のプロセスが最後の入力を受けていると SetForegroundWindow を拒む (0)。
    // CI の順で前に入力を送るゲストがあれば、前面を確かめるゲストは先に入力を送ってこのプロセスが最後の入力を
    // 受けたことにする。
    let mut earlier_input = false;
    for (_, guest) in guests.iter().filter(|(_, guest)| guest.golden) {
        let path = format!("guest/{}.c", guest.name);
        let text = repo.text(&path);
        let mut sent = false;
        let mut taken = false;
        for (at, line) in text.lines().enumerate() {
            sent |= line.contains("take_last_input()") || line.contains("key(VK_SHIFT)");
            let brings = line.contains("SetForegroundWindow(") && line.trim_start().starts_with("line(");
            taken |= sent && line.contains("SetForegroundWindow(");
            if earlier_input && (brings && !sent || line.contains(FOREGROUND_THREAD) && !taken) {
                report.add(&path, at.saturating_add(1), "CI の順で前のゲストが入力を送るのに、前面を確かめる前に入力を送って前面を取っていない (take_last_input と SetForegroundWindow)。Windows 実機は前面を渡さない");
            }
        }
        if earlier_input && !(sent && text.contains("SetForegroundWindow(")) && let Some((at, _)) = text.lines().enumerate().find(|(_, line)| line.contains(FOREGROUND_GUARD)) {
            report.add(&path, at.saturating_add(1), "前面でなければ入力を送らずに終わるのに、先に入力を送って前面を取っていない (take_last_input と SetForegroundWindow)。Windows 実機は、前のゲストが最後の入力を受けていると前面を渡さない");
        }
        earlier_input |= text.contains("SendInput(") || text.contains("take_last_input()");
    }
    let mut timed: Vec<&str> = guests.iter().map(|(_, guest)| guest).filter(|guest| guest.golden && repo.text(&format!("guest/{}.c", guest.name)).contains("timeBeginPeriod(")).map(|guest| guest.name.as_str()).collect();
    timed.sort_unstable();
    let timed = format!("\ntimed='^({})$'\n", timed.join("|"));
    if !repo.text(GUESTS_SH).contains(&timed) {
        report.add(GUESTS_SH, 1, format!("timeBeginPeriod を呼ぶゲストの一覧が、実際に呼ぶものと違う: {timed}"));
    }
    if !repo.text("guest/keyboard.c").contains(HELD_ONLY) {
        report.add("guest/keyboard.c", 1, "Shift・Ctrl・Alt のトグルのビットを記録に入れている (前に動いたゲストの打鍵の数で変わる)");
    }
    if IME_CALLS.iter().any(|call| !repo.text(WINDOWS_SH).contains(call)) {
        report.add(WINDOWS_SH, 1, "選んだゲストの前に IME の状態の窓を出す設定を切らない (届くはずのない WM_IME_NOTIFY が届き、前のゲストの全てを 45〜100 秒かけて動かし直す)");
    }
    for (_, guest) in guests.iter().skip_while(|(_, guest)| guest.name != LAST_SHOWN).skip(1).filter(|(_, guest)| guest.golden) {
        let golden = format!("guest/{}.golden", guest.name);
        if repo.text(&golden).contains(IME_SHOWN) {
            report.add(&golden, 1, format!("IME の状態の窓を出す設定の記録なのに、一覧で {LAST_SHOWN} より後にある (その前に設定を切るので、実機と合わない)"));
        }
    }
    if !repo.text(GUEST_BIN).contains(GUEST_BIN_WRITES) {
        report.add(GUEST_BIN, 1, format!("{WINDOWS_SH} が実機で動かすゲストを、実機と比べる一覧から作って書き出していない"));
    }
}

/// windows.sh が実機で動かすゲストの一覧を得る呼び出しと、その結果を失敗にする所。
const LIST_CALLS: [(&str, &str); 5] = [
    (GUESTS_SH, "    \"$native_guest\" \"$2\" \"$out\" \"${names[@]}\" > \"$table\"\n"),
    (WINDOWS_SH, "    list_guests ALL --list\n    compare_native ALL\n"),
    (WINDOWS_SH, "        list_guests \"${ordered[*]}\" --list\n        compare_native \"${ordered[*]}\"\n"),
    (WINDOWS_SH, "then ordered+=(\"$name\"); else failed=1; fi\n"),
    (WINDOWS_SH, "\nif [ \"${#differed[@]}\" -gt 0 ]; then failed=1; fi\n"),
];
/// 既定の分解能を測るゲストの前と、記録と違った測りの直後に、時計の割り込みの間隔を確かめる呼び出し。
const TIMER_CALLS: [&str; 3] = [
    "if [[ \"$name\" =~ $timed ]]; then run_native_timed \"$name\"; else",
    "if ! python -B scripts/ci/timer_resolution.py; then",
    "\"target/windows-$name.txt\" || python -B scripts/ci/timer_resolution.py --after; then",
];
/// 一覧で spi400 より後のゲストの前に、IME の状態の窓を出す設定を切る所と、spi と spi400 の前に出す設定にする所 (この二つの記録は出す設定の値)。
const IME_CALLS: [&str; 4] = [
    "    if [[ \"$1\" = spi || \"$1\" = spi400 ]]; then\n        python -B scripts/ci/ime_status.py show\n        ime=shown\n    fi\n",
    "after_spi=\" $(sed -n '1,/^name = \"spi400\"$/!s/^name = \"\\(.*\\)\"$/\\1/p' guest/guests.toml | tr '\\n' ' ')\"\n",
    "        python -B scripts/ci/ime_status.py\n        ime=hidden\n",
    "    for name in \"${listed[@]}\"; do\n        settle_ime \"$name\"\n",
];
/// キーボードの状態のうち、修飾キーは押されているかだけを見る所。
const HELD_ONLY: &str = "        if ((i >= 0x10 && i <= 0x12) || (i >= 0xA0 && i <= 0xA5)) {\n            keys[i] &= 0x80;\n        }\n";
/// IME の状態の窓を出す設定で測った、一覧で最後のゲスト。
const LAST_SHOWN: &str = "spi400";
/// 記録の、IME の状態の窓を出す設定 (SPI_GETSHOWIMEUI) が 1 の行。
const IME_SHOWN: &str = "get.0x0000006e=0x00000001 error=0x000004d2 words: 0x00000001";
/// 実機のジョブが裏で動かすものは、出力を比べない初めの二つのゲストだけで、比べ始める前に待つ。
const FIRST_INPUTS: &str = "    done > target/first-inputs.codes &";
const FIRST_WAITED: &str = "finish_first_inputs() {\n    local name left=()\n    wait\n";
/// 並べて動かすものが互いに乱さないための手順: 実機の時刻を測る間は他のものを走らせず、sake の組は自分の写しで動かし、時刻を測るゲストは
/// 他の組が終わってから動かす。
const SEPARATE: [&str; 4] = ["local root=\"target/sake-guest-$worker\"\n", "\"$(exe_of \"$name\" \"$root\")\" --fonts", "if [[ \"$name\" =~ $timed ]]; then alone+=(\"$name\"); else together+=(\"$name\"); fi\n", "\ndone\nrun_on_sake 0 1 \"${alone[@]}\" || failed=1\n"];
/// 前面のスレッドの、入力の持ち主を問う呼び出し。
const FOREGROUND_THREAD: &str = "GetGUIThreadInfo(0,";
/// 自分のウィンドウが前面でなければ入力を送らない確かめ。
const FOREGROUND_GUARD: &str = "if (GetForegroundWindow() != ";
/// 実機の出力と比べる sake の実ホストは、書体の一覧も実機で測ったものにする (試験の `FontList::Measured` と同じ)。
const MEASURED_LIST: &str = " run \"$(exe_of \"$name\" \"$root\")\" --fonts target/fonts --measured-font-list ";
/// native-guest が、一覧から選んだゲストを作って書き出し、表に載せる所。
const GUEST_BIN_WRITES: &str = "        put(BUILT, &format!(\"{}.exe\", guest.name), dir)?;\n";

/// 縦断シナリオの翻訳した実行の試験。
pub(crate) const TRANSLATED_RS: [&str; 2] = ["crates/sake/tests/translated.rs", "crates/sake/tests/translated_api.rs"];

/// 翻訳した実行で 1252 の設定 (`CodePage::Western`) を使うシナリオの名前。
fn western_scenarios(text: &str) -> Vec<&str> {
    let mut current = None;
    let mut names = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("fn the_") {
            current = rest.split_once("_scenario_translated_matches_windows").map(|(name, _)| name);
        } else if line.contains("CodePage::Western")
            && let Some(name) = current
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// 実機で動かすゲストを書き出す道具。
pub(crate) const GUEST_BIN: &str = "crates/sake-guestbuild/src/bin/native-guest.rs";

/// 互換層の関数を任意の引数で呼ぶ性質試験。
pub(crate) const GATE_RS: &str = "crates/sake/tests/gate.rs";
