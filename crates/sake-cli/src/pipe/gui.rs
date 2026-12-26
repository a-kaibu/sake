//! GUI の段: 入力の一行ごとに、`sake agent` の命令の手順を上から実行し、`read` の値を一行で出力する。
//!
//! 手順は `gui -c <命令> [-c <命令>…] <実行ファイル> [引数…]` で書く。命令は agent の `click`・`menu`・`type`・`set`・
//! `wait`・`read` で、文字を省いた `type` と `set <名指し>` は、入力の行を打つ・入れる。アプリは入力の終わりまで動き続ける。
//! 画面の読み方と操作は [`Screen`] を通すので、手順は OS に依らない。

use std::cell::RefCell;
use std::io::Write as _;
use std::process::ExitCode;
use std::rc::Rc;

use kome::Instant;
use sake::host::Written;
use sake_host_native::Pipe;
use sake_scene::Selector;

use super::stage::{Source, Step, Taken};
use crate::agent::{Action, Done, Line, Screen, parse, perform, selector, value};
use crate::{NOT_EXITED, USAGE};

/// SIGPIPE で終わったコマンドの、shell の終了コード。
const BROKEN_PIPE: u8 = 141;

/// 手順の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Instruction {
    /// 決まった命令。
    Act(Action),
    /// 入力の行を打つ。
    TypeLine,
    /// 名指した欄の中身を、入力の行にする。
    SetLine(Selector),
    /// 部品の値を一行で出力する。
    Read(Selector),
}

/// 手順の一つを読む。
fn instruction(command: &str) -> Result<Instruction, String> {
    let command = command.trim_start();
    if command.trim_end() == "type" {
        return Ok(Instruction::TypeLine);
    }
    if let Some(target) = command.strip_prefix("set ")
        && let Ok(target) = selector(target)
    {
        return Ok(Instruction::SetLine(target));
    }
    match parse(command)? {
        Line::Act(action) => Ok(Instruction::Act(action)),
        Line::Read(target) => Ok(Instruction::Read(target)),
        Line::Tree | Line::Quit => Err(format!("段の手順に使えない命令: {command}")),
    }
}

/// `gui` の後ろの引数の、手順と、残り (実行ファイルと引数)。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Script<'a> {
    steps: Vec<Instruction>,
    /// 実行ファイルと引数。
    pub(super) command: &'a [String],
}

/// `-c <命令>` の並びと、その後の実行ファイルを読む。
pub(super) fn script(words: &[String]) -> Result<Script<'_>, String> {
    let mut steps = Vec::new();
    let mut rest = words;
    while let Some((_, after)) = rest.split_first().filter(|(flag, _)| *flag == "-c") {
        let (command, after) = after.split_first().ok_or("-c の命令がありません")?;
        steps.push(instruction(command)?);
        rest = after;
    }
    if steps.is_empty() {
        return Err("gui の段には手順 (-c <命令>) が要る".to_owned());
    }
    if rest.is_empty() {
        return Err("gui の段の実行ファイルがありません".to_owned());
    }
    Ok(Script { steps, command: rest })
}

/// 届いた入力を行に分ける。
#[derive(Debug, Default, PartialEq, Eq)]
struct Lines {
    held: Vec<u8>,
    ended: bool,
}

/// 次の行の様子。
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// 一行 (改行と、その前の復帰を除く)。
    Line(Vec<u8>),
    /// 行の終わりがまだ届いていない。
    Partial,
    /// もう行は無い。
    Done,
}

impl Lines {
    /// 届いた `bytes` を足す。
    fn push(&mut self, bytes: &[u8]) {
        self.held.extend_from_slice(bytes);
    }

    /// 次の行を取り出す。入力が終わっていれば、改行の無い残りも一行。
    fn next(&mut self) -> Next {
        let mut line = if let Some(end) = self.held.iter().position(|byte| *byte == b'\n') {
            let rest = self.held.split_off(end.saturating_add(1));
            let mut line = std::mem::replace(&mut self.held, rest);
            line.pop();
            line
        } else if !self.ended {
            return Next::Partial;
        } else if self.held.is_empty() {
            return Next::Done;
        } else {
            std::mem::take(&mut self.held)
        };
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Next::Line(line)
    }
}

/// 段の出力の行き先。
pub(super) enum Output {
    /// 次の段への パイプ。
    Pipe(Rc<RefCell<Pipe>>),
    /// このコマンドの標準出力。
    Stdout,
}

impl Output {
    /// 一行を書く。読む者が居なければ偽。
    fn line(&self, mut line: Vec<u8>) -> std::io::Result<bool> {
        line.push(b'\n');
        match self {
            Output::Pipe(pipe) => Ok(pipe.borrow_mut().push(&line) == Written::All),
            Output::Stdout => {
                let mut out = std::io::stdout().lock();
                match out.write_all(&line).and_then(|()| out.flush()) {
                    Ok(()) => Ok(true),
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(false),
                    Err(error) => Err(error),
                }
            }
        }
    }
}

/// 実行中の GUI の段。
pub(super) struct Gui<S> {
    /// 終わったら `None`。
    screen: Option<S>,
    /// 起動して、入力を待つまで進めた。
    started: bool,
    steps: Vec<Instruction>,
    lines: Lines,
    /// 手順を実行している行と、次の手順の番号。
    running: Option<(Vec<u16>, usize)>,
    output: Output,
    /// 終わった後の終了コード。
    code: u8,
}

/// 理由を標準エラーへ書いた段の終わり。
fn failed(why: &str) -> Step {
    eprintln!("sake: gui: {why}");
    Step::Over(NOT_EXITED)
}

impl<S: Screen> Gui<S> {
    /// 始めた実行 `started` に、`script` の手順で入力を渡す段。
    pub(super) fn new(started: Result<S, Box<S::Ended>>, script: Script<'_>, output: Output) -> Self {
        let (screen, code) = match started {
            Ok(screen) => (Some(screen), 0),
            Err(ended) => (None, S::status(&ended)),
        };
        Gui { screen, started: false, steps: script.steps, lines: Lines::default(), running: None, output, code }
    }

    /// 起動するか、手順を一つ実行するか、次の行を取る。
    pub(super) fn step(&mut self, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let Some(screen) = self.screen.take() else { return Ok(Step::Over(self.code)) };
        if !self.started {
            self.started = true;
            return Ok(match screen.settle(Instant::ZERO) {
                Ok((screen, settled)) => self.kept(screen, settled),
                Err(ended) => Step::Over(S::status(&ended)),
            });
        }
        let Some((line, at)) = self.running.take() else { return self.take(screen, input) };
        let Some(next) = self.steps.get(at).cloned() else {
            self.screen = Some(screen);
            return Ok(Step::Ran);
        };
        self.running = Some((line.clone(), at.saturating_add(1)));
        let action = match next {
            Instruction::Act(action) => action,
            Instruction::TypeLine => Action::Type(line),
            Instruction::SetLine(target) => Action::Set(target, line),
            Instruction::Read(target) => return self.read(screen, &target),
        };
        Ok(match perform(screen, &action) {
            Done::Moved(screen, settled) => self.kept(screen, settled),
            Done::Refused(screen, why) => {
                screen.close();
                failed(&why)
            }
            Done::Ended(ended) => Step::Over(S::status(&ended)),
        })
    }

    /// 落ち着いた画面を持ち続ける。落ち着かなければ段を終える。
    fn kept(&mut self, screen: S, settled: bool) -> Step {
        if settled {
            self.screen = Some(screen);
            Step::Ran
        } else {
            screen.close();
            failed("アプリが入力を待つ所まで進まない")
        }
    }

    /// `target` の値を一行で出力する。
    fn read(&mut self, mut screen: S, target: &Selector) -> Result<Step, ExitCode> {
        let found = match value(&screen.scene(), target) {
            Ok(found) => found,
            Err(why) => {
                screen.close();
                return Ok(failed(&why));
            }
        };
        match self.output.line(found) {
            Ok(true) => {
                self.screen = Some(screen);
                Ok(Step::Ran)
            }
            Ok(false) => {
                screen.close();
                Ok(Step::Over(BROKEN_PIPE))
            }
            Err(error) => {
                eprintln!("sake: 標準出力: {error}");
                Err(ExitCode::from(USAGE))
            }
        }
    }

    /// 次の行を取って、手順を始める。
    fn take(&mut self, screen: S, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        match self.lines.next() {
            Next::Line(line) => {
                let Ok(text) = std::str::from_utf8(&line) else {
                    screen.close();
                    return Ok(failed("入力の行が UTF-8 でない"));
                };
                self.running = Some((text.encode_utf16().collect(), 0));
                self.screen = Some(screen);
                Ok(Step::Ran)
            }
            Next::Done => {
                screen.close();
                Ok(Step::Over(0))
            }
            Next::Partial => {
                self.screen = Some(screen);
                match input.take() {
                    Ok(Taken::Bytes(bytes)) => self.lines.push(&bytes),
                    Ok(Taken::Ended) => self.lines.ended = true,
                    Ok(Taken::Nothing) => return Ok(Step::Starved),
                    Err(error) => {
                        eprintln!("sake: 標準入力: {error:?}");
                        return Err(ExitCode::from(NOT_EXITED));
                    }
                }
                Ok(Step::Ran)
            }
        }
    }
}

#[cfg(test)]
mod tests;
