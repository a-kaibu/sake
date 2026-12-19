//! ウィンドウとメッセージの約束: sake が自分で送るメッセージ (CreateWindowExA・DestroyWindow・
//! 活性化・フォーカス・入力の取り出しの順序) は、どれも sake の DefWindowProcA が扱う。扱わなければ、
//! ゲストが既定の処理へ渡したところで「扱わない使い方」として止まってしまう。

use crate::{Repo, Report, Rule};

/// DefWindowProcA。
const DEFPROC_RS: &str = "crates/sake/src/win/user/defproc.rs";
/// sake が手続きへメッセージを送る所。
const USER_DIR: &str = "crates/sake/src/win/user/";

/// 手続きへ送る形 (`send(`・`Send::values(`・`Send {`・取り出しの `call(win,`)。
const SENDS: [&str; 4] = ["send(", "Send::values(", "Send {", "call(win,"];

/// 送る形のある行の WM_X と行。
fn sent(text: &str) -> Vec<(String, usize)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if !SENDS.iter().any(|form| line.contains(form)) {
            continue;
        }
        for word in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| word.starts_with("WM_")) {
            names.push((word.to_owned(), at.saturating_add(1)));
        }
    }
    names
}

/// DefWindowProcA の本体。
fn default_body(text: &str) -> &str {
    let Some(start) = text.find("fn def_window_proc_a(") else { return "" };
    let rest = text.get(start..).unwrap_or("");
    let end = rest.get(1..).and_then(|tail| tail.find("\nfn ")).map_or(rest.len(), |end| end.saturating_add(1));
    rest.get(..end).unwrap_or(rest)
}

/// match の腕の型の部分 (`=>` の前と、`|` で始まるか終わる続きの行)。
fn patterns(body: &str) -> impl Iterator<Item = &str> {
    body.lines().filter_map(|row| match row.split_once("=>") {
        Some((pattern, _)) => Some(pattern),
        None => {
            let trimmed = row.trim();
            (trimmed.starts_with('|') || trimmed.ends_with('|') || trimmed.starts_with("WM_")).then_some(trimmed)
        }
    })
}

/// sake が送るメッセージは全て DefWindowProcA が扱う。
pub fn default_handles_sent(repo: &Repo, report: &mut Report) {
    let body = default_body(repo.text(DEFPROC_RS));
    if body.is_empty() {
        report.add(DEFPROC_RS, 1, "DefWindowProcA (fn def_window_proc_a) が無い");
    }
    for (path, text) in repo.under(USER_DIR, ".rs") {
        for (name, line) in sent(text) {
            // match の腕の型 (`=>` の前と、`|` で続く行) の中に、その名前が一つの語として現れる。
            let handled = patterns(body).any(|pattern| pattern.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name));
            if !handled {
                report.add(path, line, format!("sake が送る {name} を DefWindowProcA が扱わない"));
            }
        }
    }
}

/// 自己試験: DefWindowProcA が 0x0090 を扱わなくなる。
pub(crate) fn unhandled_destroy(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace(" | WM_UAHDESTROYWINDOW", ""));
}

/// 自己試験: 活性化で送る WM_NCACTIVATE を DefWindowProcA が扱わなくなる。
pub(crate) fn unhandled_activation(repo: &mut Repo) {
    repo.edit(DEFPROC_RS, |text| text.replace("        WM_NCACTIVATE => nc_activate(win, env, at, handle, wparam),\n", ""));
}

/// スレッドのメッセージの列を作る所 (msg::queue)。
const MSG_RS: &str = "crates/sake/src/win/user/msg.rs";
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
        "crates/sake/src/win/user/seq.rs",
        "fn focus_if_queued(win: &mut Windows, thread: ThreadId, hwnd: Hwnd) {\n    if let Some(queue) = win.user.queues.get_mut(&thread) {\n        queue.focus = Some(hwnd);\n    }\n}\n",
    );
}

/// ウィンドウの構造体。
pub(crate) const WINDOW_RS: &str = "crates/sake/src/win/user/mod.rs";
/// GDI の描画。
pub(crate) const DRAW_RS: &str = "crates/sake/src/win/gdi/draw.rs";
/// PE の解析。
pub(crate) const PE_RS: &str = "crates/sake/src/pe.rs";
/// イメージの配置。
pub(crate) const LOAD_RS: &str = "crates/sake/src/load.rs";

/// `path` の `pub struct NAME {` の derive に Clone があれば報告する。
fn no_clone(repo: &Repo, report: &mut Report, path: &str, name: &str, why: &str) {
    let text = repo.text(path);
    let lines: Vec<&str> = text.lines().collect();
    let head = format!("pub struct {name} {{");
    match lines.iter().position(|line| line.starts_with(&head)) {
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
    if !repo.text(LOAD_RS).replace("\r\n", "\n").contains("    image: Image,\n") {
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

/// 自己試験: ウィンドウを複製する (複製できるようにもする)。
pub(crate) fn cloned_window_use(repo: &mut Repo) {
    repo.edit(WINDOW_RS, |text| text.replace("#[derive(Debug, PartialEq, Eq)]
pub struct Window {", "#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {"));
    repo.append("crates/sake/src/win/user/api.rs", &["fn f(win: &Windows) { let _ = win.user.window(1)", ".cloned(); }"].concat());
}

/// 自己試験: 一行の矩形でも行の全体を読み書きする。
pub(crate) fn whole_row_for_line(repo: &mut Repo) {
    repo.edit(DRAW_RS, |text| text.replace(&["layout", ".span(top, row(area.left)?, row(area.right)?)"].concat(), "layout.band(top, bottom)"));
}

/// 自己試験: load::place が Image を借り、内容を複製して書き換える。
pub(crate) fn image_by_reference(repo: &mut Repo) {
    repo.edit(LOAD_RS, |text| {
        text.replace("    image: Image,
", "    image: &Image,
").replace(
            "    let Image { mut contents, pages, relocations, imports, .. } = image;
",
            "    let mut contents = image.contents.clone();
    let pages = &image.pages;
    let relocations = &image.relocations;
    let imports = &image.imports;
",
        ).replace("for &at in &relocations", "for &at in relocations.iter()").replace("for import in &imports", "for import in imports.iter()")
    });
    repo.edit("crates/sake/src/win/modules.rs", |text| text.replace("load::place(env, self.process, image,", "load::place(env, self.process, &image,"));
    repo.edit("crates/sake/src/win/mod.rs", |text| text.replace("load::place(env, process, image,", "load::place(env, process, &image,"));
}

/// マウスの入力の届け方。
const INPUT_RS: &str = "crates/sake/src/win/user/input.rs";
/// マウスの捕まえ。
const CAPTURE_RS: &str = "crates/sake/src/win/user/capture.rs";

/// Windows 実機で測ったマウスの届き方 (guest/track.golden・guest/capture.golden) を作る行と、外したときに起きる誤り。
const MOUSE_ROUTES: [(&str, &str, &str); 4] = [
    (INPUT_RS, "Some(hwnd) if under.is_some() || button || win.user.desktop.mk() & BUTTONS != 0 => Some((hwnd, true)),", "ボタンを押していないのに、他のアプリの上の動きが捕まえたウィンドウへ届く"),
    (INPUT_RS, "    deliver_leaving(win, env)?;\n    let lparam = client_lparam(win, hwnd, pt)?;\n    let mk = win.user.desktop.mk();\n    queue_input(win, env, hwnd, WM_MOUSEMOVE,", "ウィンドウの外へ出たときの WM_MOUSELEAVE が、次の WM_MOUSEMOVE より先に届かない"),
    (CAPTURE_RS, "    super::input::mouse_move(win, env)?;", "捕まえが替わっても、カーソルの位置の WM_MOUSEMOVE を積まない"),
    (CAPTURE_RS, "        Some(lost) => {", "同じウィンドウを捕まえ直したとき、WM_CAPTURECHANGED を送らない"),
];

/// マウスの捕まえと離れの届き方が Windows 実機と同じ形を保つ。
pub fn mouse_routes(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &MOUSE_ROUTES);
}

/// 自己試験: 捕まえたウィンドウが、ボタンを押していなくても全ての動きを受ける。
pub(crate) fn capture_everywhere(repo: &mut Repo) {
    repo.edit(INPUT_RS, |text| text.replace("Some(hwnd) if under.is_some() || button || win.user.desktop.mk() & BUTTONS != 0 => Some((hwnd, true)),", "Some(hwnd) => Some((hwnd, true)),"));
}

/// 自己試験: 同じウィンドウを捕まえ直しても WM_CAPTURECHANGED を送らない。
pub(crate) fn silent_recapture(repo: &mut Repo) {
    repo.edit(CAPTURE_RS, |text| text.replace("        Some(lost) => {", "        Some(lost) if previous != next => {"))
}

/// 規則。
pub(crate) const MOUSE_RULE: Rule = Rule {
    id: "mouse-routes",
    about: "マウスの捕まえと離れの届き方 (ボタンを押していない捕まえ、外へ出た離れ、捕まえ直し) が Windows 実機と同じ形を保つ",
    check: mouse_routes,
    breaks: &[capture_everywhere, silent_recapture],
};
