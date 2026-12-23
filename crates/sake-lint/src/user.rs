//! ウィンドウとメッセージの約束: sake が自分で送るメッセージ (CreateWindowExA・DestroyWindow・
//! 活性化・フォーカス・入力の取り出しの順序) は、どれも sake の DefWindowProcA が扱う。扱わなければ、
//! ゲストが既定の処理へ渡したところで「扱わない使い方」として止まってしまう。

use crate::{Repo, Report};

/// A 版と W 版が共にする関数の名前の規則。
pub const SHARED_NAMES: crate::Rule = crate::Rule {
    id: "shared-api-names", kind: crate::Kind::Structure,
    about: "A 版と W 版が共にする user32 の関数は、関数の名前を文字種から選ぶ",
    check: shared_names,
    breaks: &[one_sided_name],
};

/// ウィンドウの DC の描ける範囲の規則。
pub const LIVE_WINDOW_DCS: crate::Rule = crate::Rule {
    id: "window-dc-live", kind: crate::Kind::Structure,
    about: "ウィンドウの DC の描ける範囲に、作ったときのクライアントの長方形を写さない",
    check: live_window_dcs,
    breaks: &[snapshot_dc],
};

/// DefWindowProcA。
const DEFPROC_RS: &str = "crates/sake/src/win/user32/defproc.rs";
/// sake が手続きへメッセージを送る所。
const USER_DIR: &str = "crates/sake/src/win/user32/";

/// コントロールにも他のウィンドウにも送る形 (EnableWindow)。ControlProc と DefWindowProcA の両方が扱う。
const EITHER: &str = "send_either(";
/// 手続きへ送る形 (`send(`・`Send::values(`・`Send {`・取り出しの `call(win,`・[`EITHER`])。
const SENDS: [&str; 5] = ["send(", "Send::values(", "Send {", "call(win,", EITHER];

/// 送る形のある行の WM_X と行。
fn sent(text: &str) -> Vec<(String, usize)> {
    sent_by(text, &SENDS)
}

/// match の腕の型 `body` の中に、名前 `name` が一つの語として現れるか。
fn handles(body: &str, name: &str) -> bool {
    patterns(body).any(|pattern| pattern.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name))
}

/// DefWindowProcA の本体。
fn default_body(text: &str) -> &str {
    let Some(start) = text.find("fn def_window_proc(") else { return "" };
    let rest = text.get(start..).unwrap_or("");
    let end = rest.get(1..).and_then(|tail| tail.find("\nfn ")).map_or(rest.len(), |end| end.saturating_add(1));
    rest.get(..end).unwrap_or(rest)
}

/// match の腕の型の部分 (`=>` の前と、`|` で始まるか終わる続きの行)。
fn patterns(body: &str) -> impl Iterator<Item = &str> {
    body.lines().filter_map(|row| if let Some((pattern, _)) = row.split_once("=>") { Some(pattern) } else {
        let trimmed = row.trim();
        (trimmed.starts_with('|') || trimmed.ends_with('|') || trimmed.starts_with("WM_")).then_some(trimmed)
    })
}

/// sake が送るメッセージは全て DefWindowProcA が扱う。
pub fn default_handles_sent(repo: &Repo, report: &mut Report) {
    let body = default_body(repo.text(DEFPROC_RS));
    if body.is_empty() {
        report.add(DEFPROC_RS, 1, "DefWindowProcA・DefWindowProcW (fn def_window_proc) が無い");
    }
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (name, line) in sent(text) {
            // match の腕の型 (`=>` の前と、`|` で続く行) の中に、その名前が一つの語として現れる。
            if !handles(body, &name) {
                report.add(path, line, format!("sake が送る {name} を DefWindowProcA が扱わない"));
            }
        }
    }
}

/// システムのコントロールの手続き (ControlProc)。
const CONTROL_RS: &str = "crates/sake/src/win/user32/control/mod.rs";
/// DefDlgProcA の既定の処理。
const DIALOG_RS: &str = "crates/sake/src/win/user32/dialog/defdlg.rs";

/// 関数 `name` の本体 (`fn name(` から次の行頭の `fn ` か `pub` の関数まで)。
fn fn_body<'a>(text: &'a str, name: &str) -> &'a str {
    let Some(start) = text.find(&format!("fn {name}(")) else { return "" };
    let rest = text.get(start..).unwrap_or("");
    let end = ["\nfn ", "\npub fn ", "\npub(super) fn ", "\npub(in crate::win) fn ", "\nconst fn ", "\npub const fn "]
        .iter()
        .filter_map(|next| rest.get(1..).and_then(|tail| tail.find(next)))
        .min()
        .map_or(rest.len(), |end| end.saturating_add(1));
    rest.get(..end).unwrap_or(rest)
}

/// 形 `forms` のある行の WM_X と行。
fn sent_by(text: &str, forms: &[&str]) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if !forms.iter().any(|form| line.contains(form)) {
            continue;
        }
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| word.starts_with("WM_")) {
            names.push((word.to_owned(), at.saturating_add(1)));
        }
    }
    names
}

/// 行 `line` の呼び出し `form` のどれかの引数に、送る番号の名前 (WM_X) が無いか。
fn hides_message(line: &str, form: &str) -> bool {
    line.split(form).skip(1).any(|rest| !rest.split(')').next().unwrap_or("").contains("WM_"))
}

/// sake の手続きのままのコントロール (`send_control(`・`Send::control(`) へ送るメッセージは ControlProc が、
/// sake の手続きのままのダイアログ (`send_dialog(`) へ送るメッセージは DefDlgProcA の既定の処理が扱う。番号の名前は引数に直に書く。
pub fn own_procedures_handle_sent(repo: &Repo, report: &mut Report) {
    let targets: [(&str, &str, &str, &[&str]); 2] = [
        (CONTROL_RS, "control_proc", "ControlProc", &["send_control(", "Send::control(", EITHER]),
        (DIALOG_RS, "default", "DefDlgProcA の既定の処理", &["send_dialog("]),
    ];
    for (file, function, title, forms) in targets {
        let body = fn_body(repo.text(file), function);
        if body.is_empty() {
            report.add(file, 1, format!("{title} (fn {function}) が無い"));
            continue;
        }
        for (path, text) in repo.under(USER_DIR, ".rs") {
            for (name, line) in sent_by(text, forms) {
                if !handles(body, &name) {
                    report.add(path, line, format!("sake が送る {name} を {title} が扱わない"));
                }
            }
            for (at, line) in text.lines().enumerate() {
                if !line.trim_start().starts_with("//") && !line.contains("fn ") && forms.iter().any(|form| hides_message(line, form)) {
                    report.add(path, at.saturating_add(1), format!("送る番号の名前 (WM_X) を引数に直に書いていないので、{title} が扱うかを確かめられない"));
                }
            }
        }
    }
}

/// 自己試験: ControlProc が WM_CANCELMODE を扱わなくなる。
pub(crate) fn unhandled_cancel_mode(repo: &mut Repo) {
    repo.edit(CONTROL_RS, |text| text.replace("        WM_ENABLE | WM_CANCELMODE => {", "        WM_ENABLE => {"));
}

/// 自己試験: 手続きを差し替えていてもよいコントロールへ、ControlProc の扱わない番号を送る。
pub(crate) fn unhandled_either(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/family.rs", |text| text.replace("send_either(WM_ENABLE, TRUE)", "send_either(WM_UNKNOWN, TRUE)"));
}

/// 自己試験: 送る番号を閉包の引数で受け取り、名前を同じ行に書かない (体験版 9ecf の EnableWindow の書き方)。
pub(crate) fn hidden_either(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/family.rs", |text| text.replace("send_either(WM_ENABLE, TRUE)", "send_either(message, TRUE)"));
}

/// 自己試験: DefDlgProcA の既定の処理が WM_INITDIALOG を扱わなくなる。
pub(crate) fn unhandled_init_dialog(repo: &mut Repo) {
    repo.edit(DIALOG_RS, |text| text.replace("control::WM_SETFONT | WM_INITDIALOG | ", "control::WM_SETFONT | "));
}

/// 自己試験: DefWindowProcA が 0x0090 を扱わなくなる。
pub(crate) fn unhandled_destroy(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace(" | WM_UAHDESTROYWINDOW", ""));
}

/// 自己試験: 活性化で送る WM_NCACTIVATE を DefWindowProcA が扱わなくなる。
pub(crate) fn unhandled_activation(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace("        WM_NCACTIVATE => nc_activate(ctx, handle, wparam),\n", ""));
}

/// スレッドのメッセージの列を作る所 (msg::queue)。
const MSG_RS: &str = "crates/sake/src/win/user32/msg.rs";
/// 列が無ければ黙って書き込みを飛ばす形。
const SKIPPING: [&str; 3] = ["if let Some(", "for_each(", ".map(|"];

/// スレッドの列への書き込みは msg::queue を通す: 列がまだ無いスレッド (最初の呼び出しの前の
/// フォーカスなど) の書き込みを、`queues.get_mut` の `None` で黙って捨てない。
pub fn queue_writes(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(USER_DIR, ".rs") {
        if path == MSG_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if line.contains("queues.get_mut(") && SKIPPING.iter().any(|form| line.contains(form)) {
                report.add(path, at.saturating_add(1), "列が無ければ書き込みを捨てる queues.get_mut: msg::queue で列を作るか、無いことを誤りにする");
            }
        }
    }
}

/// 自己試験: 列が無ければフォーカスを捨てる書き込み。
pub(crate) fn skipped_focus(repo: &mut Repo) {
    repo.append(
        "crates/sake/src/win/user32/seq.rs",
        "fn focus_if_queued(win: &mut Windows, thread: ThreadId, hwnd: Hwnd) {\n    if let Some(queue) = win.user32.queues.get_mut(&thread) {\n        queue.focus = Some(hwnd);\n    }\n}\n",
    );
}

/// ウィンドウの構造体。
pub(crate) const WINDOW_RS: &str = "crates/sake/src/win/user32/mod.rs";
/// GDI の描画。
pub(crate) const DRAW_RS: &str = "crates/sake/src/win/gdi32/draw/mod.rs";
/// PE の解析。
pub(crate) const PE_RS: &str = "crates/sake-pe/src/lib.rs";
/// イメージの配置。
pub(crate) const LOAD_RS: &str = "crates/sake/src/load.rs";

/// `path` の `pub struct NAME` (型の引数を持つものも) の derive に Clone があれば報告する。
fn no_clone(repo: &Repo, report: &mut Report, path: &str, name: &str, why: &str) {
    let text = repo.text(path);
    let lines: Vec<&str> = text.lines().collect();
    let heads = [format!("pub struct {name} {{"), format!("pub struct {name}<")];
    match lines.iter().position(|line| heads.iter().any(|head| line.starts_with(head))) {
        None => report.add(path, 1, format!("pub struct {name} が無い")),
        Some(at) => {
            let mut attributes = lines.get(..at).unwrap_or(&[]).iter().rev().take_while(|line| line.starts_with("#[") || line.starts_with("///"));
            if attributes.any(|line| line.starts_with("#[derive(") && line.contains("Clone")) {
                report.add(path, at.saturating_add(1), format!("{name} が Clone を実装している ({why})"));
            }
        }
    }
}

/// 大きな内容を複製しない: Window (面の画素) と Image (イメージの内容) は Clone を実装せず、
/// load::place は Image を受け取ってその場で書き換え、一行の矩形の読み書き (SetPixel・GetPixel・
/// 一行の転送) はその列の帯 (Layout::span) だけを読み書きする。
pub fn no_bulk_copies(repo: &Repo, report: &mut Report) {
    no_clone(repo, report, WINDOW_RS, "Window", "面の画素ごと複製する。借りて読む");
    no_clone(repo, report, PE_RS, "Image", "イメージの内容ごと複製する。load::place へ渡す");
    if !repo.text(LOAD_RS).replace("\r\n", "\n").contains("    image: Image<A>,\n") {
        report.add(LOAD_RS, 1, "load::place が Image を受け取っていない (内容を複製して書き換える)");
    }
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            if line.contains(".window(") && line.contains(").cloned()") {
                report.add(path, at.saturating_add(1), "ウィンドウを複製している。借りるか、要る値だけを写す");
            }
        }
    }
    if !repo.text(DRAW_RS).contains("layout.span(") {
        report.add(DRAW_RS, 1, "一行の矩形でも行の全体を読み書きしている (Layout::span を使う)");
    }
}

/// 文字種 (`Encoding`) を引数に取る関数の本体に書いた、片方の文字種の関数の名前 (`"SetWindowTextA"` など) と行。
/// `pick("…A", "…W")` で両方から選ぶ行は数えない。
fn one_sided_names(text: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    let mut shared = false;
    for (at, line) in text.lines().enumerate() {
        if !line.starts_with(' ') && line.contains("fn ") && line.ends_with('{') {
            shared = line.contains("encoding: Encoding");
        } else if line == "}" {
            shared = false;
        }
        let code = line.trim_start();
        if !shared || code.starts_with("//") || code.contains(".pick(") {
            continue;
        }
        for name in line.split('"').skip(1).step_by(2) {
            let api = name.len() > 4 && name.starts_with(|c: char| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric());
            let ends = name.strip_suffix(['A', 'W']).is_some_and(|stem| stem.ends_with(|c: char| c.is_ascii_lowercase()));
            if api && ends {
                found.push((name.to_owned(), at.saturating_add(1)));
            }
        }
    }
    found
}

/// A 版と W 版が共にする関数は、止めるときの関数の名前を文字種から選ぶ: 片方の名前を書くと、W 版の呼び出しが A 版の名前で止まる。
fn shared_names(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (name, line) in one_sided_names(text) {
            report.add(path, line, format!("A 版と W 版が共にする関数に片方の名前 {name} を書いている (引数の名前か Encoding::pick を使う)"));
        }
    }
}

/// 自己試験: 共にする関数が A 版の名前で止める。
fn one_sided_name(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replacen("    let api = encoding.def_proc();\n", "    let api = \"DefWindowProcA\";\n", 1));
}

/// GetDC の類のウィンドウの DC の描ける範囲に、その時のクライアントの長方形を写さない: 大きさを変えたり見せたりした後も
/// 使い続ける DC (guest/widewin.golden の clip_shown) が、古い範囲のままになる。全体なら `None` を渡す。
fn live_window_dcs(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let makes = ["window_dc(", "aim_dc(", "kept_dc("].iter().any(|call| line.contains(call));
            if makes && line.contains("Region::rect(") {
                report.add(path, at.saturating_add(1), "ウィンドウの DC の描ける範囲に今の長方形を写している (クライアントの全体なら None を渡す)");
            }
        }
    }
}

/// 自己試験: GetDC がその時の長方形を写す。
fn snapshot_dc(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/paint.rs", |text| text.replacen("kept_dc(ctx, API, Hwnd(hwnd), None)?", "kept_dc(ctx, API, Hwnd(hwnd), Some(Region::rect(bounds)))?", 1));
}
