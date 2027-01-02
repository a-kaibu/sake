//! 置かれた実行ファイルと指定から、実行するものと実行の設定を組む (実行・計測・保存・記録が共に使う)。

use sake::compat::Profile as Compat;
use sake::run::{Arguments, FontList, OpenGl, PopupMenus, Screen, Stdin, join_arguments};
use sake_node_core::given::Given;

use super::*;

/// 使えない指定の理由。
pub(super) type Refusal = String;

/// 実行の報告に書く、使えない指定の理由の行。
pub(super) fn refused(why: Refusal) -> String {
    format!("error {why}\n")
}

/// 置かれた実行ファイル・指定・添えるファイル・標準入力から実行するものを組み、指定と一緒に `use_it` へ渡す。置かれた領域は空になる。
/// 指定を置かなければ、実行ファイルだけの実行するもの。
pub(super) fn placed<R>(use_it: impl FnOnce(Program<'_>, Option<&Given<'_>>) -> Result<R, Refusal>) -> Result<R, Refusal> {
    let exe = INPUT.with(taken);
    let words = ARGUMENTS.with(taken);
    let stdin = STANDARD_INPUT.with(taken);
    let beside = BESIDE.with(|beside| core::mem::take(&mut *beside.borrow_mut()));
    if words.is_empty() {
        return use_it(Program::exe(&exe), None);
    }
    let given = Given::read(&words).ok_or_else(|| "指定の語が使えない".to_owned())?;
    let name = ExeName::new(given.name).ok_or_else(|| format!("{}: 実行ファイルの名前は空でなく、制御文字と \\ / : * ? \" < > | を含まない", given.name))?;
    let (mut libraries, mut fonts) = (Vec::new(), Vec::new());
    for file in &beside {
        let (name, bytes) = file.parts().ok_or_else(|| "添えるファイルの名前が UTF-8 でない".to_owned())?;
        if file.is_font() {
            fonts.push(MachineFont { name, bytes });
        } else {
            libraries.push(Library { name, bytes: bytes.into() });
        }
    }
    let arguments: Vec<String> = given.arguments.iter().map(|&argument| argument.to_owned()).collect();
    let line = join_arguments(&arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| "引数に制御文字がある".to_owned())?;
    let font_list = match given.font_list {
        "supplied" => FontList::Supplied,
        "measured" => FontList::Measured,
        other => return Err(format!("書体の一覧 {other}")),
    };
    let stdin = match given.stdin {
        "nul" => Stdin::Nul,
        "pipe" => Stdin::Pipe(&stdin),
        other => return Err(format!("標準入力 {other}")),
    };
    let program = Program::exe(&exe).with_libraries(&libraries).with_fonts(&fonts).named(name).listing(font_list).with_arguments(arguments).with_stdin(stdin);
    use_it(program, Some(&given))
}

/// 実行の設定: `base` に指定の画面・ポップアップメニュー・OpenGL・互換設定を当てる。
pub(super) fn applied(given: &Given<'_>, exe: &[u8], base: Options) -> Result<Options, Refusal> {
    let mut options = base;
    if let Some(screen) = given.screen {
        options.screen = Screen::from_name(screen).ok_or_else(|| format!("--screen の値 {screen}"))?;
    }
    options.popup_menus = match given.popup_menus {
        "unsupported" => PopupMenus::Unsupported,
        "undrawn" => PopupMenus::Undrawn,
        other => return Err(format!("ポップアップメニュー {other}")),
    };
    options.opengl = match given.opengl {
        "generic" => OpenGl::Generic,
        "driver" => OpenGl::Driver,
        other => return Err(format!("OpenGL {other}")),
    };
    let Some(compat) = given.compat else { return Ok(options) };
    let compat = Compat::parse(compat).map_err(|error| format!("互換設定の {} 行目: {}", error.line, error.reason))?;
    compat.apply(exe, options).map_err(|_| "実行ファイルが互換設定の対象 (sha256) と違う".to_owned())
}
