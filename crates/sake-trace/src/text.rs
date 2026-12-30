//! 記録のテキストの形。
//!
//! ```text
//! sake-trace 4
//! runtime <ランタイムの revision>
//! image <実行ファイルの SHA-256>
//! executor <実行器の識別>
//! step-limit <命令の数の上限>
//! limits <kome の資源の上限>
//! speakers <virtual|none>
//! codepage <932|1252>
//! <やり取り>...
//! end <終わり方>
//! steps <実行した命令の数>
//! ```
//!
//! やり取りは 1 行に一つで、空白で区切った語の列である。バイト列と名前は 16 進で書き、空なら
//! `-` と書く。時刻はナノ秒、I/O 要求は `スロット.世代.発行元` と書く。
//!
//! | やり取り | 形 |
//! | --- | --- |
//! | begin | `begin <実行の識別>` |
//! | halted | `halted` |
//! | open | `open <道筋> <rwt> <never\|if-missing\|new> ok <ファイル> <0\|1>`、`open … err <失敗>` |
//! | change | `change <道筋> <mkdir\|mktree\|rmdir\|rmfile> ok`、`change … err <失敗>` |
//! | list | `list <道筋> ok <数> <名前> <file <長さ>\|dir>…`、`list <道筋> err <失敗>` |
//! | close | `close <ファイル>` |
//! | submit | `submit <要求> <番号> <時刻> read <ファイル> <位置> <長さ>`、`… write <ファイル> <位置> <内容>` |
//! | cancel | `cancel <要求> <時刻>` |
//! | poll | `poll <時刻> none`、`poll <時刻> <要求> <番号> done <量> <内容>`、`… failed <番号> <量> <内容>`、`… cancelled <量> <内容>` |
//! | next-ready | `next-ready none`、`next-ready pending`、`next-ready <時刻>` |
//! | await | `await none`、`await <時刻>` |
//! | now・sleep | `now <時刻>`、`sleep <時刻>` |
//! | wall | `wall <1601 年からの 100 ナノ秒> <UTC から地方時を引いた分>` |
//! | ran | `ran <命令の数> <写した画素の数>` |
//! | write | `write <out\|err> <内容> ok`、`write … err <失敗>` |
//! | input | `input <時刻> none`、`input <時刻> <入力>` |
//! | next-input | `next-input none`、`next-input <時刻>` |
//!
//! 画面と音の行は [`outputs`] が定める。
//!
//! 入力は `move <横> <縦>`、`button <left\|right\|middle> <down\|up>`、`wheel <量>`、
//! `key <仮想キー> <走査コード> <-\|e> <down\|up>`、`text <UTF-16 の単位> <down\|up>`、`focus <in\|out>`、
//! `ime start`、`ime compose <UTF-8>`、`ime commit <UTF-8>`、`ime end` と書く。
//!
//! 道筋は名前ごとに 16 進で書いて `/` でつなぐ。名前の無い道筋は `.` と書く。

mod hex;
mod listing;
mod pending;
mod relocation;
mod outputs;

pub use self::pending::inputs;

use self::hex::{hex, unhex};
use kome::{HostError, Instant, IoOutcome};

use super::{Event, FORMAT, Header, IoKey, Polled, ReplayError, TicketKey, Trace};
use sake::host::{FileIdentity, Button, Change, Create, WallClock, Work, FileToken, HostPath, Ime, InputEvent, OpenHow, Opened, Ready, Scan, StorageError, Stream, Written, Transfer, Vk};
use sake::run::{CodePage, OpenGl, PopupMenus, Screen, Speakers};
use sake::text::Wtf8;
mod words;
use words::Words;
mod write;
use write::error;
pub use write::line;
mod event;
pub use event::event;
use event::field;

/// 記録をテキストにする。
///
/// # 契約
/// - 後: 形式の行、見出し (runtime, image, executor, step-limit, limits, speakers, codepage, screen)、やり取り一つに一行、end、steps の順のテキスト。`parse` で読むと同じ記録に戻る @test(any_recorded_run_replays_the_same)
#[must_use]
pub fn write(trace: &Trace) -> String {
    let mut out = String::new();
    let header = &trace.header;
    out.push_str(&format!("{FORMAT}\n"));
    out.push_str(&format!("runtime {}\n", header.runtime));
    out.push_str(&format!("image {}\n", hex(&header.image)));
    out.push_str(&format!("executor {}\n", header.executor));
    out.push_str(&format!("step-limit {}\n", header.step_limit));
    out.push_str(&format!("limits {}\n", header.limits));
    out.push_str(&format!("speakers {}\n", header.speakers.name()));
    out.push_str(&format!("codepage {}\n", header.code_page.name()));
    out.push_str(&format!("screen {}\n", header.screen.name()));
    // 開かないのが既定で、行が無い。
    if header.popup_menus == PopupMenus::Undrawn {
        out.push_str(UNDRAWN_MENUS);
        out.push('\n');
    }
    // GDI Generic が既定で、行が無い。
    if header.opengl == OpenGl::Driver {
        out.push_str(OPENGL_DRIVER);
        out.push('\n');
    }
    for event in &trace.events {
        out.push_str(&line(event));
        out.push('\n');
    }
    out.push_str(&format!("end {}\n", trace.end));
    out.push_str(&format!("steps {}\n", trace.steps));
    out
}

/// ポップアップメニューを絵を描かずに開く実行の見出しの行。
const UNDRAWN_MENUS: &str = "popup-menus undrawn";
/// ドライバーのある OpenGL の実行の行。
const OPENGL_DRIVER: &str = "opengl driver";

/// テキストから記録を読む。
///
/// # 契約
/// - 拒む: 形式の行が違えば `Version`、見出し (runtime, image, executor, step-limit, limits, speakers, codepage, screen) の順や形、やり取りの行、end と steps の行が違うか後に行があれば `Format` @test(the_text_format_is_refused_line_by_line)
/// - 後: `write` の書いたテキストを読んだ記録 @test(any_recorded_run_replays_the_same)
/// - 失敗: 何も変えない @test(the_text_format_is_refused_line_by_line)
pub fn parse(text: &str) -> Result<Trace, ReplayError> {
    let mut lines = text.lines().enumerate().peekable();
    match lines.next() {
        Some((_, first)) if first == FORMAT => {}
        Some((_, first)) => return Err(ReplayError::Version(first.to_owned())),
        None => return Err(ReplayError::Format { line: 1, reason: "空の記録" }),
    }
    let runtime = field(&mut lines, "runtime")?.1.to_owned();
    let (line, image) = field(&mut lines, "image")?;
    let image = unhex(image).and_then(|image| <[u8; 32]>::try_from(image).ok()).ok_or(ReplayError::Format { line, reason: "SHA-256 の形でない" })?;
    let executor = field(&mut lines, "executor")?.1.to_owned();
    let (line, step_limit) = field(&mut lines, "step-limit")?;
    let step_limit = step_limit.parse().map_err(|_| ReplayError::Format { line, reason: "数でない" })?;
    let limits = field(&mut lines, "limits")?.1.to_owned();
    let (line, speakers) = field(&mut lines, "speakers")?;
    let speakers = Speakers::from_name(speakers).ok_or(ReplayError::Format { line, reason: "音の出力装置の名前でない" })?;
    let (line, code_page) = field(&mut lines, "codepage")?;
    let code_page = CodePage::from_name(code_page).ok_or(ReplayError::Format { line, reason: "コードページの番号でない" })?;
    let (line, screen) = field(&mut lines, "screen")?;
    let screen = Screen::from_name(screen).ok_or(ReplayError::Format { line, reason: "画面の大きさでない" })?;
    let popup_menus = match lines.next_if(|(_, text)| *text == UNDRAWN_MENUS) {
        Some(_) => PopupMenus::Undrawn,
        None => PopupMenus::Unsupported,
    };
    let opengl = match lines.next_if(|(_, text)| *text == OPENGL_DRIVER) {
        Some(_) => OpenGl::Driver,
        None => OpenGl::Generic,
    };
    let mut events = Vec::new();
    let end = loop {
        let (at, text) = lines.next().ok_or(ReplayError::Format { line: 0, reason: "終わり方の行が無い" })?;
        match text.strip_prefix("end ") {
            Some(end) => break end.to_owned(),
            None => events.push(event(text, at.saturating_add(1))?),
        }
    };
    let (line, steps) = field(&mut lines, "steps")?;
    let steps = steps.parse().map_err(|_| ReplayError::Format { line, reason: "数でない" })?;
    if let Some((at, _)) = lines.next() {
        return Err(ReplayError::Format { line: at.saturating_add(1), reason: "命令の数の後に行がある" });
    }
    Ok(Trace { header: Header { runtime, image, executor, step_limit, limits, speakers, code_page, screen, popup_menus, opengl }, events, end, steps })
}
