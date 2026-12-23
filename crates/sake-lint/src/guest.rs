//! 縦断シナリオのゲスト (guest/*.c) の約束: 入口は何かを書く前に標準出力のハンドルを取る。
//! 取らなければ、書いたものは全て黙って消え (WriteFile が NULL のハンドルで失敗する)、実機の
//! 出力が空になる。SEH のハンドラを積むゲストは NO_SEH の像にならないように作り、RtlUnwind は
//! レジスタを保って呼ぶ (どちらも、取り違えると Windows 実機でハンドラが呼ばれないか壊れる)。

use crate::guests::GUESTS_TOML;
use crate::{Repo, Report};

/// ゲストの源。
const GUEST_DIR: &str = "guest/";
/// 入口。
const ENTRY: &str = "void entry(void) {";
/// 機械語で書いた入口 (naked) が中身の関数を呼ぶか、そこへ移る命令。32 ビットの C の名前には `_` が付く。
const TO_BODY: [&str; 2] = ["call _", "jmp "];
/// 戻る入口をコンパイルエラーにする宣言 (-Werror=invalid-noreturn)。戻ると、DLL の作ったスレッドが残る間、実機の
/// プロセスが終わらない (guest/entryret.golden)。
const WIN_H: &str = "guest/win.h";
const NEVER_RETURNS: &str = "__declspec(noreturn) void entry(void);\n";
/// 標準出力のハンドルを取る文。
const STDOUT: &str = "out = GetStdHandle(STD_OUTPUT_HANDLE);";
/// 書く関数 (out.h)。
const WRITES: [&str; 3] = ["put(", "line(", "put_hex("];

/// `entry` にある入口が naked なら、機械語が呼ぶか移る先の関数の位置。
fn body_of_naked(text: &str, entry: usize) -> Option<usize> {
    let (before, after) = text.split_at_checked(entry)?;
    before.lines().next_back().filter(|line| line.contains("naked"))?;
    let name = after.split_once("\n}")?.0.lines().find_map(|line| TO_BODY.iter().find_map(|to| line.split_once(to)))?.1;
    text.find(&format!(" {}(void) {{", name.split(|letter: char| !letter.is_ascii_alphanumeric()).next()?))
}

/// 入口は戻れない型で、書く前に標準出力のハンドルを取る。
pub fn entries(repo: &Repo, report: &mut Report) {
    if !repo.text(WIN_H).contains(NEVER_RETURNS) {
        report.add(WIN_H, 1, "入口を戻れない型 (noreturn) で宣言していない (入口から戻るゲストは実機で終わらないことがある)");
    }
    for (path, text) in repo.under(GUEST_DIR, ".c") {
        let Some(entry) = text.find(ENTRY) else { continue };
        let start = body_of_naked(text, entry).unwrap_or(entry);
        let body = text.get(start..).unwrap_or("");
        let first_write = WRITES.iter().filter_map(|write| body.find(write)).min();
        let line = text.get(..start).map_or(0, |before| before.lines().count()).saturating_add(1);
        match (body.find(STDOUT), first_write) {
            (Some(handle), Some(write)) if handle < write => {}
            (Some(_), None) => {}
            (Some(_) | None, _) => report.add(path, line, format!("入口が書く前に {STDOUT} を呼ばない (出力が全て消える)")),
        }
    }
}

/// 自己試験: GUI のゲストが標準出力のハンドルを取らない。
pub(crate) fn missing_stdout(repo: &mut Repo) {
    repo.edit("guest/gui.c", |text| text.replace(&format!("    {STDOUT}\n"), ""));
}

/// 文字列の幅を尋ねる呼び出し。成功した後の最後のエラーは、同じ Windows でも実行によって元のままか 0 になる。
const WIDTH_CALL: &str = "= GetTextExtentPoint32";
/// 最後のエラーをそのまま書く形。
const RAW_ERROR: [&str; 2] = ["put_error()", "GetLastError()"];
/// 幅を尋ねた後の最後のエラーを書いてよい関数 (0 を書かない)。
const WIDTH_ERROR: &str = "put_width_error()";
/// 自己試験に使う、幅を尋ねるゲスト。
const WIDTH_GUEST: &str = "guest/fontglyph.h";

/// 幅を尋ねた答えを受け取った関数の残りで、最後のエラーをそのまま書かない。
pub fn width_error(repo: &Repo, report: &mut Report) {
    if !repo.text(WIDTH_GUEST).contains(WIDTH_ERROR) {
        report.add(WIDTH_GUEST, 1, format!("幅を尋ねた後の最後のエラーを書く関数 {WIDTH_ERROR} が無い"));
    }
    for (path, text) in repo.under(GUEST_DIR, ".c").chain(repo.under(GUEST_DIR, ".h")) {
        let mut measured = false;
        for (at, line) in text.lines().enumerate() {
            if line.starts_with('}') || line.contains("SetLastError(") {
                measured = false;
            } else if line.contains(WIDTH_CALL) {
                measured = true;
            } else if measured && RAW_ERROR.iter().any(|raw| line.contains(raw)) {
                report.add(path, at.saturating_add(1), format!("GetTextExtentPoint32 の後の最後のエラーは実行ごとに変わる (元のままか 0): {WIDTH_ERROR} で書く"));
            }
        }
    }
}

/// 自己試験: 幅を尋ねた後の最後のエラーをそのまま書く。
pub(crate) fn raw_width_error(repo: &mut Repo) {
    repo.edit(WIDTH_GUEST, |text| text.replace(&format!("    {WIDTH_ERROR};\n"), "    put_error();\n"));
}

/// 他のプロセスが動かす値の性質を、限られた回数のうちに成り立つかで確かめる関数 (guest/again.h)。
const AGAIN: &str = "again(";
/// 同じゲストが両方を呼ぶと、割り込みの遅れで一度だけ外れて見える性質を比べる呼び出しの組。
const SHARED_ANSWERS: [(&str, &str); 2] = [("GetTickCount()", "timeGetTime()"), ("GetTempFileNameA(", "+ 1u")];
/// 両方を呼ぶが互いには比べないファイルと理由。
const NOT_COMPARED: [(&str, &str); 2] = [
    ("guest/clockspin.c", "それぞれの時計を、同じ時計の前の値とだけ比べる"),
    ("guest/crt/proofs/kernelbase.c", "証明が置いた値と比べる (時計は動かない)"),
];
/// 自己試験に使う、他のプロセスが動かす値のゲスト。
const SHARED_GUESTS: [&str; 2] = ["guest/tickcount.c", "guest/tmpname.c"];

/// 他のプロセスが動かす値を比べるゲストは、一度の答えをそのまま書かない。
pub fn shared_answers(repo: &Repo, report: &mut Report) {
    for guest in SHARED_GUESTS {
        if !SHARED_ANSWERS.iter().any(|&pair| compares(repo.text(guest), pair)) {
            report.add(guest, 1, "他のプロセスが動かす値を比べるゲストが、規則の見る形でない");
        }
    }
    for (path, text) in repo.under(GUEST_DIR, ".c") {
        if NOT_COMPARED.iter().any(|(known, _)| *known == path) {
            continue;
        }
        if !text.contains(AGAIN) && let Some((first, second)) = SHARED_ANSWERS.iter().find(|&&pair| compares(text, pair)) {
            report.add(path, 1, format!("{first} と {second} の比べた答えは、他のプロセスや割り込みの遅れで一度だけ外れる: {AGAIN}…) (guest/again.h) で確かめる"));
        }
    }
}

/// ゲストの文 `text` が、組 `pair` の両方を使うか。
fn compares(text: &str, (first, second): (&str, &str)) -> bool {
    text.contains(first) && text.contains(second)
}

/// 自己試験: 続けて頼んだ二つの番号を一度だけ比べる。
pub(crate) fn single_temp_numbers(repo: &mut Repo) {
    repo.edit("guest/tmpname.c", |text| text.replace("again(adjacent)", "adjacent()"));
}

/// 自己試験: 二つの時計を一度だけ比べる。
pub(crate) fn single_clocks(repo: &mut Repo) {
    repo.edit("guest/tickcount.c", |text| text.replace("again(near)", "near()"));
}

/// 自己試験: 入口から戻るゲストの中身が標準出力のハンドルを取らない。
pub(crate) fn missing_stdout_naked(repo: &mut Repo) {
    repo.edit("guest/entryret.c", |text| text.replace(&format!("    {STDOUT}\n"), ""));
}

/// 自己試験: 機械語の入口から移る先が標準出力のハンドルを取らない。
pub(crate) fn missing_stdout_jump(repo: &mut Repo) {
    repo.edit("guest/x64call.c", |text| text.replace(&format!("    {STDOUT}\n"), ""));
}

/// 自己試験: 入口の宣言から noreturn を外す。
pub(crate) fn returning_entry(repo: &mut Repo) {
    repo.edit(WIN_H, |text| text.replace(NEVER_RETURNS, "void entry(void);\n"));
}

/// 変数か引数のアドレスを語にする式。
const ADDRESS_WORD: &str = "(DWORD)&";
/// 入口のスタックポインタを測るゲスト。
const DEPTH_GUEST: &str = "guest/ddresidue.c";

/// スタックポインタは引数のアドレスから数えず、入口の最初の命令 (naked の関数) で取る。clang は引数を自分の枠に置き直し、その場所を
/// 引数のアドレスにするので、808 の EnumDisplayModes の深さを 8 バイト深く読み違えた。
pub fn stack_depths(repo: &Repo, report: &mut Report) {
    if !repo.text(DEPTH_GUEST).contains("movl %esp, _here") {
        report.add(DEPTH_GUEST, 1, "入口のスタックポインタを最初の命令で取っていない");
    }
    for (path, text) in repo.under(GUEST_DIR, ".c").chain(repo.under(GUEST_DIR, ".h")) {
        for (at, line) in text.lines().enumerate() {
            if line.split(ADDRESS_WORD).skip(1).any(counts_from_address) {
                report.add(path, at.saturating_add(1), "引数のアドレスからスタックポインタを数えない (コンパイラが引数を置き直す): naked の関数の最初の命令で ESP を取る");
            }
        }
    }
}

/// 式 `(DWORD)&` の後の文 `rest` が、名前だけの変数のアドレスに数を足すか引くか。
fn counts_from_address(rest: &str) -> bool {
    let after = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_').trim_start_matches(')').trim_start();
    after.starts_with('-') || after.starts_with('+')
}

/// 自己試験: 入口のスタックポインタを引数のアドレスから数える。
pub(crate) fn depth_from_argument(repo: &mut Repo) {
    repo.edit(DEPTH_GUEST, |text| text.replace("DWORD below = top - here;", "DWORD below = top - ((DWORD)&desc - 4);"));
}

/// 自己試験: 入口の命令でスタックポインタを取らない。
pub(crate) fn depth_without_entry(repo: &mut Repo) {
    repo.edit(DEPTH_GUEST, |text| text.replace("movl %esp, _here", "movl %ebp, _here"));
}

/// SEH のゲストの約束 ([`seh_images`]・[`unwind_saves`]・[`stack_registrations`])。
pub fn seh(repo: &Repo, report: &mut Report) {
    seh_images(repo, report);
    unwind_saves(repo, report);
    stack_registrations(repo, report);
}

/// SEH の登録はスタックに置く: Windows はスタックの範囲の外の登録を壊れた連なりとして、ハンドラを呼ばずにプロセスを終わらせる
/// (guest/guard.h の元の dwrite.h の最初の版は静的な登録で、例外を捕まえられなかった)。
fn stack_registrations(repo: &Repo, report: &mut Report) {
    for suffix in [".c", ".h"] {
        for (path, text) in repo.under(GUEST_DIR, suffix) {
            for (at, line) in text.lines().enumerate() {
                let global = line.starts_with("Registration ") && line.ends_with(';');
                if global || line.trim_start().starts_with("static Registration ") {
                    report.add(path, at.saturating_add(1), "SEH の登録をスタックの外に置く (Windows がハンドラを呼ばない): 関数の自動変数にする");
                }
            }
        }
    }
}

/// 自己試験: 例外を捕まえる登録を静的な変数にする。
pub(crate) fn static_registration(repo: &mut Repo) {
    repo.edit("guest/guard.h", |text| text.replacen("    Registration ", "    static Registration ", 1));
}

/// SEH のハンドラを積む書き方: guest/seh.h の呼び出し、clang の `__try`、C++ の例外 (guest/cxxlink.h)、例外を起こしても続ける
/// 呼び出し (guest/guard.h と、それを使う guest/d3d9guard.h・guest/dwrite.h)。
const REGISTERS: [&str; 6] = ["attempt(&", "__try {", "#include \"cxxlink.h\"", "#include \"guard.h\"", "#include \"d3d9guard.h\"", "#include \"dwrite.h\""];
/// 自分で SafeSEH の表を作る印と、NO_SEH の像を確かめる印。
const OWN_TABLE: &str = ".safeseh ";
const NO_SEH_IMAGE: &str = "IMAGE_DLLCHARACTERISTICS_NO_SEH";

/// SEH のハンドラを積むゲストは、lld-link の既定の /SAFESEH が立てる NO_SEH (Windows がハンドラを全て拒む)
/// を避けて /SAFESEH:NO で作るか、自分で SafeSEH の表を作るか、NO_SEH の像を確かめるゲストである。
fn seh_images(repo: &Repo, report: &mut Report) {
    let listed: Vec<String> = crate::guests::listed(repo, report).into_iter().filter(|(_, guest)| !guest.safeseh).map(|(_, guest)| guest.name).collect();
    if listed.is_empty() {
        report.add(GUESTS_TOML, 1, "safeseh = false のゲストが無い");
    }
    for (path, text) in repo.under(GUEST_DIR, ".c") {
        if !REGISTERS.into_iter().any(|how| text.contains(how)) {
            continue;
        }
        let name = path.trim_start_matches(GUEST_DIR).trim_end_matches(".c");
        let marked = text.contains(OWN_TABLE) || text.contains(NO_SEH_IMAGE);
        match (listed.iter().any(|entry| entry == name), marked) {
            (true, false) | (false, true) => {}
            (false, false) => report.add(path, 1, "SEH のハンドラを積むが /SAFESEH:NO で作らない (NO_SEH の像になり Windows がハンドラを拒む)"),
            (true, true) => report.add(path, 1, "SafeSEH の表か NO_SEH の像を確かめるゲストを /SAFESEH:NO で作る"),
        }
    }
}

/// 自己試験: 続けられない例外のゲストを既定の /SAFESEH で作る。
pub(crate) fn default_safeseh(repo: &mut Repo) {
    repo.edit(GUESTS_TOML, |text| text.replace("(`guest/sehrefuse.c`)。\"\ngolden = true\nsafeseh = false\n", "(`guest/sehrefuse.c`)。\"\ngolden = true\n"));
}

/// 自己試験: C++ の例外のゲストを、既定の /SAFESEH で作る。
pub(crate) fn default_cxx(repo: &mut Repo) {
    repo.edit(GUESTS_TOML, |text| text.replace("(`guest/cxx.c`)。\"\ngolden = true\nsafeseh = false\n", "(`guest/cxx.c`)。\"\ngolden = true\n"));
}

/// 自己試験: `__try` を使うゲストを、既定の /SAFESEH で作る。
pub(crate) fn default_try(repo: &mut Repo) {
    repo.edit(GUESTS_TOML, |text| text.replace("(`guest/purecall.c`)。\"\ngolden = true\nsafeseh = false\n", "(`guest/purecall.c`)。\"\ngolden = true\n"));
}

/// 自己試験: 例外を起こしても続けるゲストを、既定の /SAFESEH で作る。
pub(crate) fn default_guard(repo: &mut Repo) {
    repo.edit(GUESTS_TOML, |text| text.replace("(`guest/d3d9bind.c`)。\"\ngolden = true\nsafeseh = false\n", "(`guest/d3d9bind.c`)。\"\ngolden = true\n"));
}

/// RtlUnwind の宣言 (guest/seh.h)。
const UNWIND_DECLARATION: &str = "IMPORT DWORD WINAPI RtlUnwind(";

/// ゲストは RtlUnwind を C から直に呼ばない: Windows 実機の RtlUnwind は呼び出し元へ戻るとき EBX・ESI・EDI
/// を保たないので、保って呼ぶ unwind_to (guest/sehseen.h) を使う。
fn unwind_saves(repo: &Repo, report: &mut Report) {
    for suffix in [".c", ".h"] {
        for (path, text) in repo.under(GUEST_DIR, suffix) {
            for (at, line) in text.lines().enumerate() {
                if line.contains("RtlUnwind(") && !line.starts_with(UNWIND_DECLARATION) {
                    report.add(path, at.saturating_add(1), "RtlUnwind を直に呼ぶ (EBX・ESI・EDI が壊れる): unwind_to を使う");
                }
                if line.contains("->handler)(") {
                    report.add(path, at.saturating_add(1), "登録のハンドラを直に呼ぶ (ntdll のハンドラは引数を片付けることがある): call_handler を使う");
                }
            }
        }
    }
}

/// 自己試験: 底の登録のシナリオがハンドラを直に呼ぶ。
pub(crate) fn direct_handler(repo: &mut Repo) {
    repo.edit("guest/sehbottom.c", |text| text.replace("call_handler(bottom->handler, &record,", "((Handler)bottom->handler)(&record,"));
}

/// 自己試験: 巻き戻しのシナリオが RtlUnwind を直に呼ぶ。
pub(crate) fn direct_unwind(repo: &mut Repo) {
    repo.edit("guest/seh.c", |text| text.replace("value = unwind_to(&chain[2], NULL, 0x777);", "value = RtlUnwind(&chain[2], NULL, NULL, 0x777);"));
}
