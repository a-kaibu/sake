//! `sake pipe`: Linux・Mac・Windows のコマンドを、前の段の標準出力を次の段の標準入力にしてつなぎ、交互に進める。
//! Linux と Mac の段は一つの kome の `Kernel` を分け合う。Windows の段は、保存できる実行 ([`sake::session::Session`]) が
//! 自分の `Kernel` を持つので、パイプのバイトだけでつなぐ。
//!
//! スレッドは使わない。後ろの段から順に進め、入力が何も届いていない段と、次の段のパイプに [`CAPACITY`] 以上たまった段は
//! 休ませる。どの段も進めなければ、眠る段の時刻か、外の標準入力が届くまで待つ。

use std::cell::RefCell;
use std::io;
use std::process::ExitCode;
use std::rc::Rc;

use sake::run::Reference;
use sake_host_native::Pipe;
use sake_mac::input::Span;

use crate::input::StandardInput;
use crate::{NOT_EXITED, USAGE};

mod channel;
mod gui;
mod stage;

use channel::Reading;
use stage::{Executors, Source, Stage, Step};

/// 使い方。
pub(crate) const HELP: &str = "  sake pipe <段> -- <段> [-- …]  (段は <実行ファイル> [引数…] か gui [--fonts <フォントのフォルダー>] [--mount <ゲストの名前>=<ホストの名前>]… -c <agent の命令> [-c …] <実行ファイル> [引数…])";

/// 書く側を止める、たまった長さ (Linux のパイプの大きさ)。
const CAPACITY: usize = 65_536;

/// `args` を `--` で区切った、二つ以上の空でないコマンドに分ける。
fn split(args: &[String]) -> Option<Vec<&[String]>> {
    let commands: Vec<&[String]> = args.split(|word| word == "--").collect();
    (commands.len() >= 2 && commands.iter().all(|command| !command.is_empty())).then_some(commands)
}

/// 段と段の間のパイプ (`pipes[i]` は段 `i` の出力で、段 `i + 1` の入力)。
type Pipes = Vec<Rc<RefCell<Pipe>>>;

/// 段 `at` を一度進める。休ませたら `None`。
fn turn(stages: &mut [Stage<'_>], pipes: &Pipes, spaces: &mut stage::Shared, outer: &mut StandardInput, at: usize) -> Result<Option<Step>, ExitCode> {
    let full = pipes.get(at).is_some_and(|pipe| pipe.borrow().len() >= CAPACITY);
    let Some(stage) = stages.get_mut(at) else { return Ok(None) };
    if full {
        return Ok(None);
    }
    let Some(input) = at.checked_sub(1).and_then(|before| pipes.get(before)) else {
        return stage.step(spaces, &mut Source::Outer(outer)).map(Some);
    };
    // 進める間は、入力のパイプを取り出して持つ (書く側はこの間は進まない)。
    let mut pipe = input.take();
    let stepped = stage.step(spaces, &mut Source::Pipe(Reading(&mut pipe)));
    input.replace(pipe);
    stepped.map(Some)
}

/// 段を全て終わりまで進めて、最後の段の終了コードを返す。
fn run(commands: &[&[String]]) -> Result<u8, ExitCode> {
    let pipes: Pipes = (1..commands.len()).map(|_| Rc::new(RefCell::new(Pipe::default()))).collect();
    let mut executors: Executors = commands.iter().map(|_| Reference).collect();
    let mut spaces = stage::Shared::default();
    let mut outer = StandardInput::new(io::stdin());
    let mut stages = Vec::new();
    for (at, (command, executor)) in commands.iter().zip(executors.iter_mut()).enumerate() {
        stages.push(stage::load(&mut spaces, command, pipes.get(at).cloned(), executor)?);
    }
    let mut ended: Vec<Option<u8>> = commands.iter().map(|_| None).collect();
    loop {
        if let (true, Some(Some(last))) = (ended.iter().all(Option::is_some), ended.last()) {
            return Ok(*last);
        }
        let mut moved = false;
        let mut wakes = None;
        let mut waits_for_outer = false;
        // 読む側を先に進める。
        for at in (0..stages.len()).rev() {
            if ended.get(at).is_none_or(Option::is_some) {
                continue;
            }
            match turn(&mut stages, &pipes, &mut spaces, &mut outer, at)? {
                Some(Step::Ran) => moved = true,
                Some(Step::Over(code)) => {
                    moved = true;
                    if let Some(end) = ended.get_mut(at) {
                        *end = Some(code);
                    }
                    if let Some(out) = pipes.get(at) {
                        out.borrow_mut().close();
                    }
                    if let Some(input) = at.checked_sub(1).and_then(|before| pipes.get(before)) {
                        input.borrow_mut().abandon();
                    }
                }
                Some(Step::Sleeping(until)) => wakes = Some(wakes.map_or(until, |other: Span| other.min(until))),
                Some(Step::Starved) => waits_for_outer |= at == 0,
                None => {}
            }
        }
        if !moved {
            stage::wait(&mut outer, wakes, waits_for_outer).map_err(|why| {
                eprintln!("sake: {why}");
                ExitCode::from(NOT_EXITED)
            })?;
        }
    }
}

/// `args` は `sake pipe` の後ろの引数。終了コードは、最後の段のもの。
pub(crate) fn main(args: &[String]) -> Result<ExitCode, ExitCode> {
    let Some(commands) = split(args) else {
        eprintln!("sake: 使い方:\n{HELP}");
        return Err(ExitCode::from(USAGE));
    };
    run(&commands).map(ExitCode::from)
}
