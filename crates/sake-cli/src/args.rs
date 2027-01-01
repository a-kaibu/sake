//! コマンドの引数の読み取りと使い方。

use std::path::{Path, PathBuf};

use sake::run::{CodePage, FontList, OpenGl, PopupMenus, Screen, Speakers};
use sake_trace::Keep;

use crate::mount::Mount;

pub(crate) const HELP: &str = "使い方:
  sake run <実行ファイル> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--compat <互換設定>] [--bench]
  sake record <実行ファイル> <記録> [--root <ディレクトリ>] [--steps <上限>] [--speakers <virtual|none>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--compat <互換設定>] [--bench]
  sake replay <実行ファイル> <記録>
  sake minimize <実行ファイル> <記録> <出力> [--keep-output <文字列>]
  (run・record・replay・minimize は [--fonts <ディレクトリ>] で機械のフォントを、[--stdin <ファイル|->] で標準入力を、終わりの
   [-- <引数>…] でゲストの引数を渡し、[--measured-font-list] で書体の一覧を実機で測った全てにする。run と record の [--undrawn-menus] はポップアップメニューを絵を描かずに開き、[--opengl-driver] はドライバーのある機械の OpenGL 2.x を見せる)
  sake agent <実行ファイル|.app の束> [--root <ディレクトリ>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--mount <ゲストの名前>=<ホストの名前>]…
  sake linux [--env <名前>=<値>]… [--steps <上限>] [--mount <ゲストの名前>=<ホストの名前>]… <実行ファイル> [引数…]
  sake pipe <実行ファイル> [引数…] -- <実行ファイル> [引数…] [-- …]
  sake prof <run|replay|top|folded|flame|report|triage|summary|diff|fetch> …   (docs/profiler.md)";

pub(crate) enum Command {
    Run { exe: Exe, root: Option<PathBuf>, steps: Option<u64>, speakers: Option<Speakers>, code_page: Option<CodePage>, screen: Option<Screen>, popup_menus: PopupMenus, opengl: OpenGl, compat: Option<PathBuf>, record: Option<PathBuf>, bench: bool },
    Agent { exe: Exe, root: Option<PathBuf>, code_page: Option<CodePage>, screen: Option<Screen>, mounts: Vec<Mount> },
    Replay { exe: Exe, trace: PathBuf },
    Minimize { exe: Exe, trace: PathBuf, out: PathBuf, keep: Keep },
}

/// 実行ファイルと、添える機械のフォントのディレクトリ (`--fonts`) と、書体の一覧 (`--measured-font-list`)、標準入力の中身の
/// ファイル (`--stdin`)、`--` の後の引数。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Exe {
    pub(crate) path: PathBuf,
    pub(crate) fonts: Option<PathBuf>,
    pub(crate) font_list: FontList,
    pub(crate) stdin: Option<PathBuf>,
    pub(crate) arguments: Vec<String>,
}

/// コマンドと、その引数と選択肢。
pub(crate) fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let command = args.next().ok_or("コマンドがありません")?;
    let mut positional = Vec::new();
    let mut root = None;
    let mut steps = None;
    let mut speakers = None;
    let mut code_page = None;
    let mut screen = None;
    let mut compat = None;
    let mut keep_output = None;
    let mut bench = false;
    let mut popup_menus = PopupMenus::Unsupported;
    let mut opengl = OpenGl::Generic;
    let mut fonts = None;
    let mut font_list = FontList::Supplied;
    let mut stdin = None;
    let mut arguments = Vec::new();
    let mut mounts = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(args.next().ok_or("--root の値がありません")?)),
            "--steps" => {
                let value = args.next().ok_or("--steps の値がありません")?;
                steps = Some(value.parse::<u64>().map_err(|error| format!("--steps の値 {value}: {error}"))?);
            }
            "--speakers" => {
                let value = args.next().ok_or("--speakers の値がありません")?;
                speakers = Some(Speakers::from_name(&value).ok_or(format!("--speakers の値 {value}: virtual か none"))?);
            }
            "--codepage" => {
                let value = args.next().ok_or("--codepage の値がありません")?;
                code_page = Some(CodePage::from_name(&value).ok_or(format!("--codepage の値 {value}: 932 か 1252"))?);
            }
            "--screen" => {
                let value = args.next().ok_or("--screen の値がありません")?;
                screen = Some(value.parse::<Screen>().map_err(|unknown| format!("--screen の値 {unknown}"))?);
            }
            "--mount" => mounts.push(Mount::parse(&args.next().ok_or("--mount の値がありません")?)?),
            "--keep-output" => keep_output = Some(args.next().ok_or("--keep-output の値がありません")?.into_bytes()),
            "--bench" => bench = true,
            "--undrawn-menus" => popup_menus = PopupMenus::Undrawn,
            "--opengl-driver" => opengl = OpenGl::Driver,
            "--fonts" => fonts = Some(PathBuf::from(args.next().ok_or("--fonts の値がありません")?)),
            "--measured-font-list" => font_list = FontList::Measured,
            "--compat" => compat = Some(PathBuf::from(args.next().ok_or("--compat の値がありません")?)),
            "--stdin" => stdin = Some(PathBuf::from(args.next().ok_or("--stdin の値がありません")?)),
            "--" => arguments.extend(args.by_ref()),
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    if compat.is_some() && speakers.is_some() {
        return Err("--compat と --speakers は一緒に使えない (互換設定が音の装置を決める)".to_owned());
    }
    let options = root.is_some() || steps.is_some() || speakers.is_some() || code_page.is_some() || screen.is_some() || compat.is_some() || bench;
    let mut positional = positional.into_iter();
    let mut next = |what: &str| positional.next().ok_or(format!("{what}がありません"));
    let exe = |path: PathBuf| Exe { path, fonts: fonts.clone(), font_list, stdin: stdin.clone(), arguments: arguments.clone() };
    let parsed = match command.as_str() {
        "run" | "record" | "replay" if keep_output.is_some() => return Err("--keep-output は minimize だけで使う".to_owned()),
        "run" => Command::Run { exe: exe(next("実行ファイル")?), root, steps, speakers, code_page, screen, popup_menus, opengl, compat, record: None, bench },
        "record" => Command::Run { exe: exe(next("実行ファイル")?), record: Some(next("記録")?), root, steps, speakers, code_page, screen, popup_menus, opengl, compat, bench },
        "agent" if steps.is_some() || speakers.is_some() || compat.is_some() || bench || keep_output.is_some() => return Err("agent の選択肢は --root・--codepage・--screen・--fonts・--measured-font-list だけ".to_owned()),
        "agent" if stdin.as_deref() == Some(Path::new("-")) => return Err("agent の標準入力は命令に使う (--stdin - は使えない)".to_owned()),
        "agent" => Command::Agent { exe: exe(next("実行ファイル")?), root, code_page, screen, mounts },
        _ if !mounts.is_empty() => return Err("--mount は Linux の実行ファイル (linux と agent) だけで使う".to_owned()),
        "replay" | "minimize" if options => return Err(format!("{command} は記録の設定で実行する (--root・--steps・--speakers・--codepage・--screen・--compat・--bench は使えない)")),
        "replay" => Command::Replay { exe: exe(next("実行ファイル")?), trace: next("記録")? },
        "minimize" => {
            let keep = match keep_output {
                Some(text) if text.is_empty() => return Err("--keep-output の値が空".to_owned()),
                Some(text) => Keep::Output(text),
                None => Keep::End,
            };
            Command::Minimize { exe: exe(next("実行ファイル")?), trace: next("記録")?, out: next("出力")?, keep }
        }
        other => return Err(format!("知らないコマンド: {other}")),
    };
    match positional.next() {
        Some(extra) => Err(format!("余分な引数: {}", extra.display())),
        None => Ok(parsed),
    }
}
