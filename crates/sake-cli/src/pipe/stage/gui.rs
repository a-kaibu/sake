//! `gui` の段: 画面を持つアプリを、入力の一行ごとに手順で動かす。

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use sake::host::Clock;
use sake::run::{FontList, PopupMenus};
use sake_host_native::{NativeHost, Pipe};

use super::super::gui::{self, Gui, Output};
use super::{Stage, failed};
use crate::{USAGE, read};

/// `gui` の後ろの引数の段。アプリは自分のカーネルで動き、他の段とはパイプのバイトだけでつなぐ。アプリの標準出力は
/// 標準エラーへ出る。
pub(super) fn gui<'r>(words: &[String], output: Option<Rc<RefCell<Pipe>>>) -> Result<Stage<'r>, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let (fonts, words) = match words.split_first_chunk::<2>() {
        Some(([flag, dir], rest)) if flag == "--fonts" => (Some(PathBuf::from(dir)), rest),
        Some(_) | None => (None, words),
    };
    let script = gui::script(words).map_err(usage)?;
    let Some((path, arguments)) = script.command.split_first() else { return Err(ExitCode::from(USAGE)) };
    let path = PathBuf::from(path);
    let output = output.map_or(Output::Stdout, Output::Pipe);
    let screen_host = |root: PathBuf| NativeHost::new(root).with_virtual_clock().with_output_on_stderr();
    let no_fonts = || if fonts.is_some() { Err(usage("--fonts は Windows の実行ファイルだけで使う".to_owned())) } else { Ok(()) };
    if crate::agent::linux::is_elf(&path) {
        no_fonts()?;
        let contents = read(&path)?;
        // ホストとファイルの木は、段が終わるまで (このコマンドの終わりまで) 使う。
        let host = Box::leak(Box::new(screen_host(PathBuf::new())));
        let words = crate::agent::linux::command_line(&path, arguments).map_err(usage)?;
        let disk = Box::leak(Box::new(crate::agent::linux::disk(host.wall(), &words, &contents, &[]).map_err(usage)?));
        let started = crate::agent::linux::start(host, disk, &words, crate::agent::linux::options()).map_err(usage)?;
        return Ok(Stage::GuiLinux(Box::new(Gui::new(started, script, output))));
    }
    if crate::agent::mac::is_macho(&path) {
        no_fonts()?;
        let contents = read(&path)?;
        let words: Vec<&[u8]> = script.command.iter().map(String::as_bytes).collect();
        let Some(name) = words.first().copied() else { return Err(ExitCode::from(USAGE)) };
        let files = sake_mac::home::files().map_err(|why| failed("標準の記述子", &why))?;
        let program = sake_mac::run::Program { exe: &contents, contents: sake_mac::stack::Contents { path: name, arguments: &words, environment: &[] } };
        let started = crate::agent::mac::start(screen_host(PathBuf::new()), files, program, sake_mac::run::Options::default());
        return Ok(Stage::GuiMac(Box::new(Gui::new(started, script, output))));
    }
    let exe = crate::Exe { path: path.clone(), fonts, font_list: FontList::Supplied, stdin: None, arguments: arguments.to_vec() };
    let root = path.parent().map_or_default(PathBuf::from);
    crate::with_program(&exe, |program| {
        // 画面の木で操作するので、絵の描けないポップアップメニューも開く。
        let options = sake::run::Options { popup_menus: PopupMenus::Undrawn, ..sake::run::Options::default() };
        Ok(Stage::GuiWindows(Box::new(Gui::new(crate::agent::windows::start(screen_host(root), program, options), script, output))))
    })
}
