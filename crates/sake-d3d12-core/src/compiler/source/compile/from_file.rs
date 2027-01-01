//! ファイルから翻訳する呼び出し。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Operation;

use super::super::super::container::E_FAIL;
use super::super::super::failure;
use super::super::preprocessing::Given;
use super::super::reading::{Name, Progress, Reading};
use super::super::{Got, Job, Moved, Program, Work, ask, broken, done};
use super::{Asked, Text, translate};

/// D3DCompileFromFile の待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Filing {
    /// ANSI にした名前の長さ。
    Length,
    /// ANSI にした名前。
    Name,
    /// ファイルの中身。
    Load(Reading),
}

/// D3DCompileFromFile の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct FromFile {
    /// UTF-16 の名前の番地。
    wide: u32,
    /// ANSI にした名前。
    name: Vec<u8>,
    /// 引数。
    asked: Asked,
    /// 待っていること。
    filing: Filing,
}

impl FromFile {
    /// 名前を ANSI の `room` バイトに変える呼び出し。
    fn convert(self, room: u32) -> Moved {
        let to = if room == 0 { Argument::Value(0) } else { Argument::Block(vec![0; host_len(room)]) };
        let args = vec![Argument::Value(0), Argument::Value(0), Argument::Value(self.wide), Argument::Value(u32::MAX), to, Argument::Value(room), Argument::Value(0), Argument::Value(0)];
        ask(Work::Kernel("WideCharToMultiByte", args), Job::Compile(Box::new(self)))
    }

    /// 届いた `got` で進める。名前を変えられなければ E_FAIL、読めなければ Win32 のエラーの HRESULT で、どちらも出力先は元のまま。
    pub(in super::super) fn resume(mut self, guest: &mut Guest<'_>, got: Got) -> Moved {
        let progress = match core::mem::replace(&mut self.filing, Filing::Length) {
            Filing::Length => {
                let room = got.returned()?.value;
                if room == 0 {
                    return done(E_FAIL);
                }
                self.filing = Filing::Name;
                return self.convert(room);
            }
            Filing::Name => {
                let returned = got.returned()?;
                if returned.value == 0 {
                    return done(E_FAIL);
                }
                self.name.clone_from(returned.blocks.last().ok_or(broken("ANSI の名前"))?);
                Reading::start(Name::Wide(self.wide))
            }
            Filing::Load(reading) => reading.resume(guest, got)?,
        };
        match progress {
            Progress::Ask(work, reading) => {
                self.filing = Filing::Load(reading);
                ask(work, Job::Compile(Box::new(self)))
            }
            Progress::Done(Ok(text)) => translate(guest, Text::File { text, name: self.name }, self.asked),
            Progress::Done(Err(error)) => done(failure(error)),
        }
    }
}

/// D3DCompileFromFile — ファイルのソースを翻訳する。
pub struct CompileFromFile;

impl Operation for CompileFromFile {
    type Args = (Va, Va, Va, Va, Va, Flags, Flags, WordOut, WordOut);
    type State<'a> = Program<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: 名前を ANSI にし、読む者だけを許して開き、全体を読んでから翻訳する。読めない名前は access violation @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    fn start(Program { mut guest, word }: Program<'_>, (wide, defines, include, entry, target, flags, effect, code, errors): Self::Args) -> Moved {
        let wide = wide.get();
        if wide != 0 {
            guest.wide_string(Va::new(wide), usize::MAX)?;
        }
        let asked = Asked { given: Given { name: 0, defines: defines.get(), include: include.get(), code, errors, word }, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival: None };
        FromFile { wide, name: Vec::new(), asked, filing: Filing::Length }.convert(0)
    }

    fn resume(program: Program<'_>, job: Job, got: Got) -> Moved {
        job.resume(program.guest, got)
    }
}
