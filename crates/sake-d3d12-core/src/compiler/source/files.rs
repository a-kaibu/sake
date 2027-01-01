//! D3DReadFileToBlob と D3DWriteBlobToFile。

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::step::Operation;

use super::super::failure;
use super::reading::{INVALID_HANDLE, Name, Progress, Reading, opening, transfer};
use super::{Got, Job, Moved, Program, S_OK, Work, ask, broken, done, method_at};

/// ID3DBlob の GetBufferPointer の、表の中の番号。
const GET_BUFFER_POINTER: u32 = 3;
/// ID3DBlob の GetBufferSize の、表の中の番号。
const GET_BUFFER_SIZE: u32 = 4;

/// D3DReadFileToBlob の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Loading {
    /// 出力先。
    out: WordOut,
    /// 読み込み。読み終えて ID3DBlob を待つ間は `None`。
    reading: Option<Reading>,
}

/// 読み込みを `progress` へ進める。
fn load(out: WordOut, progress: Progress) -> Moved {
    match progress {
        Progress::Ask(work, reading) => ask(work, Job::Load(Loading { out, reading: Some(reading) })),
        Progress::Done(Ok(bytes)) => ask(Work::Blob(bytes), Job::Load(Loading { out, reading: None })),
        Progress::Done(Err(error)) => done(failure(error)),
    }
}

impl Loading {
    /// 届いた `got` で進める。
    pub(super) fn resume(self, guest: &mut Guest<'_>, got: Got) -> Moved {
        if let Some(reading) = self.reading {
            return load(self.out, reading.resume(guest, got)?);
        }
        let blob = got.word()?.ok_or(broken("読んだ中身の ID3DBlob"))?;
        guest.write(self.out.at(), &self.out.encoded(blob))?;
        done(S_OK)
    }
}

/// D3DReadFileToBlob — ファイルの中身の ID3DBlob。
pub struct ReadFileToBlob;

impl Operation for ReadFileToBlob {
    type Args = (Va, WordOut);
    type State<'a> = Guest<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: 読む者だけを許して開き、全体を読む。読み終えたら ID3DBlob と S_OK、失敗なら Win32 のエラーの HRESULT で出力先は元のまま。最後のエラーは CreateFileW の決めたもの @test(sake::guests d3dfiles::the_default_host_matches_windows)
    fn start(_: Guest<'_>, (name, out): Self::Args) -> Moved {
        load(out, Reading::start(Name::Wide(name.get())))
    }

    fn resume(guest: Guest<'_>, job: Job, got: Got) -> Moved {
        job.resume(guest, got)
    }
}

/// D3DWriteBlobToFile の待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Writing {
    /// CreateFileW。
    Open,
    /// 開けなかった最後のエラー。
    OpenFailed,
    /// GetBufferSize。
    Size,
    /// GetBufferPointer。
    Pointer {
        /// 中身の大きさ。
        size: u32,
    },
    /// WriteFile。
    Write,
    /// 書けなかった最後のエラー。
    WriteFailed,
    /// CloseHandle。
    Close {
        /// 関数の答え。
        answer: u32,
    },
}

/// D3DWriteBlobToFile の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Saving {
    /// 書く ID3DBlob。
    blob: u32,
    /// プログラムの番地の幅。
    word: Word,
    /// 開いたファイル。
    file: u32,
    /// 待っていること。
    writing: Writing,
}

impl Saving {
    /// 届いた `got` で進める。開いてから ID3DBlob の方法を呼び、書いて閉じる。
    pub(super) fn resume(self, guest: &mut Guest<'_>, got: Got) -> Moved {
        let Self { blob, word, file, writing } = self;
        let close = |file: u32, answer: u32| ask(Work::Kernel("CloseHandle", vec![Argument::Value(file)]), Job::Save(Self { blob, word, file, writing: Writing::Close { answer } }));
        let (file, work, writing) = match writing {
            Writing::Open => {
                let file = got.returned()?.value;
                if file == INVALID_HANDLE {
                    (file, Work::LastError, Writing::OpenFailed)
                } else {
                    (file, Work::At(method_at(guest, ComObject(blob), GET_BUFFER_SIZE, word)?, vec![Argument::Value(blob)]), Writing::Size)
                }
            }
            Writing::OpenFailed | Writing::WriteFailed => {
                let answer = failure(got.word()?.ok_or(broken("最後のエラー"))?);
                return if matches!(writing, Writing::OpenFailed) { done(answer) } else { close(file, answer) };
            }
            Writing::Size => {
                let size = got.returned()?.value;
                (file, Work::At(method_at(guest, ComObject(blob), GET_BUFFER_POINTER, word)?, vec![Argument::Value(blob)]), Writing::Pointer { size })
            }
            Writing::Pointer { size } => {
                let at = got.returned()?.value;
                (file, transfer("WriteFile", file, at, size), Writing::Write)
            }
            Writing::Write => {
                if got.returned()?.value != 0 {
                    return close(file, S_OK);
                }
                (file, Work::LastError, Writing::WriteFailed)
            }
            Writing::Close { answer } => return done(answer),
        };
        ask(work, Job::Save(Self { blob, word, file, writing }))
    }
}

/// D3DWriteBlobToFile — ID3DBlob の中身をファイルに書く。
pub struct WriteBlobToFile;

impl Operation for WriteBlobToFile {
    type Args = (ComObject, Va, Bool32);
    type State<'a> = Program<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: `overwrite` が 0 なら新しいファイルだけに、他はどのファイルにも、読む者だけを許して開いて書く。開けなければ Win32 のエラーの HRESULT。最後のエラーは CreateFileW の決めたもの @test(sake::guests d3dfiles::the_default_host_matches_windows)
    fn start(program: Program<'_>, (blob, name, overwrite): Self::Args) -> Moved {
        const WRITE: u32 = 0x4000_0000;
        const CREATE_NEW: u32 = 1;
        const CREATE_ALWAYS: u32 = 2;
        let disposition = if overwrite.0 == 0 { CREATE_NEW } else { CREATE_ALWAYS };
        ask(opening(Name::Wide(name.get()), WRITE, disposition), Job::Save(Saving { blob: blob.0, word: program.word, file: INVALID_HANDLE, writing: Writing::Open }))
    }

    fn resume(program: Program<'_>, job: Job, got: Got) -> Moved {
        job.resume(program.guest, got)
    }
}
