//! ファイルと ID3DBlob の間を移す関数と、他の関数が使うファイルの読み込み。どれも kernel32 の関数をゲストの呼び出しとして使う。

use sake_save::Save;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api};
use sake::win::args::{Bool32, ComObject};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::{Reply, state};

use super::task::{Target, Task, call};
use super::{D3dcompiler, blob, needs};

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(D3dcompiler, "D3DReadFileToBlob", read_file_to_blob),
    api!(D3dcompiler, "D3DWriteBlobToFile", write_blob_to_file),
];

/// 開けなかったハンドル。
const INVALID_HANDLE: u32 = 0xFFFF_FFFF;
/// GENERIC_READ。
const READ: u32 = 0x8000_0000;
/// GENERIC_WRITE。
const WRITE: u32 = 0x4000_0000;
/// CREATE_NEW。
const CREATE_NEW: u32 = 1;
/// CREATE_ALWAYS。
const CREATE_ALWAYS: u32 = 2;
/// OPEN_EXISTING。
const OPEN_EXISTING: u32 = 3;
/// ERROR_OUTOFMEMORY。
const OUT_OF_MEMORY: u32 = 14;
/// ID3DBlob の GetBufferPointer の、表の中の番号。
const GET_BUFFER_POINTER: u32 = 3;
/// ID3DBlob の GetBufferSize の、表の中の番号。
const GET_BUFFER_SIZE: u32 = 4;

/// Win32 のエラー `error` の HRESULT。
///
/// # 契約
/// - 後: 失敗の印と、Win32 の部類と、下の 16 ビット @kani(d3dcompiler_error_results)
///
/// 篩型で絞らない: 番号はどの値でも
pub(super) const fn failure(error: u32) -> u32 {
    0x8007_0000 | (error & 0xFFFF)
}

/// 開くファイルの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Name {
    /// ANSI の名前。
    Narrow(Vec<u8>),
    /// UTF-16 の名前の番地。
    Wide(u32),
}

/// ファイルを開く関数と引数。
///
/// # 契約
/// - 後: 読む者を許して開く @test(sake::guests d3dfiles::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの値でも
fn opening(name: Name, access: u32, disposition: u32) -> (Target, Vec<Arg>) {
    const SHARE_READ: u32 = 1;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    let (function, name) = match name {
        Name::Narrow(name) => ("CreateFileA", Arg::Block([name.as_slice(), b"\0"].concat())),
        Name::Wide(at) => ("CreateFileW", Arg::Value(at)),
    };
    let rest = [access, SHARE_READ, 0, disposition, ATTRIBUTE_NORMAL, 0].map(Arg::Value);
    (Target::Kernel(function), core::iter::once(name).chain(rest).collect())
}

/// ファイルの読み込みの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Reading {
    /// CreateFile を待つ。
    #[save(1)]
    Open,
    /// GetFileSize を待つ。
    #[save(2)]
    Size {
        /// ファイル。
        #[save(1)]
        file: u32,
    },
    /// ReadFile を待つ。
    #[save(3)]
    Read {
        /// ファイル。
        #[save(1)]
        file: u32,
        /// 読み込み先のブロック。
        #[save(2)]
        at: u32,
    },
    /// CloseHandle を待つ。
    #[save(4)]
    Close(#[save(1)] Result<Vec<u8>, u32>),
}

/// 読み込みの次にすること。
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// 関数を呼んで、続きの状態で待つ。
    Call(Target, Vec<Arg>, Reading),
    /// 済んだ。中身か Win32 のエラー。
    Done(Result<Vec<u8>, u32>),
}

impl Reading {
    /// ファイル `name` を読み始める。
    ///
    /// # 契約
    /// - 後: 開く呼び出し @test(sake::guests d3dfiles::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの値でも
    pub(super) fn start(name: Name) -> Step {
        let (target, args) = opening(name, READ, OPEN_EXISTING);
        Step::Call(target, args, Self::Open)
    }

    /// ファイル `file` を閉じる。読んだ答えは `outcome`。
    fn close(file: u32, outcome: Result<Vec<u8>, u32>) -> Step {
        Step::Call(Target::Kernel("CloseHandle"), vec![Arg::Value(file)], Self::Close(outcome))
    }

    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: 読んだ中身がゲストから読めなければ `End`
    /// - 後: 次の呼び出しか、読み終えた中身。失敗は、開いていれば閉じてから最後のエラー @test(sake::guests d3dfiles::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Step, End>)]
    pub(super) fn returned(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Step, End> {
        match self {
            Self::Open if result == INVALID_HANDLE => Ok(Step::Done(Err(needs::last_error(ctx)?))),
            Self::Open => Ok(Step::Call(Target::Kernel("GetFileSize"), vec![Arg::Value(result), Arg::Value(0)], Self::Size { file: result })),
            Self::Size { file } if result == 0 => Ok(Self::close(file, Ok(Vec::new()))),
            Self::Size { file } => {
                let Some(at) = needs::heap_alloc(ctx, result)? else { return Ok(Self::close(file, Err(OUT_OF_MEMORY))) };
                let args = vec![Arg::Value(file), Arg::Value(at), Arg::Value(result), Arg::Block(vec![0; 4]), Arg::Value(0)];
                Ok(Step::Call(Target::Kernel("ReadFile"), args, Self::Read { file, at }))
            }
            Self::Read { file, at } => {
                let outcome = if result == 0 {
                    Err(needs::last_error(ctx)?)
                } else {
                    let count = contents.last().and_then(|bytes| bytes.first_chunk::<4>()).ok_or(state("読んだ数"))?;
                    let count = host_len(u32::from_le_bytes(*count));
                    Ok(abi::read_vec(ctx.process(), ctx.env(), Va::new(at), count).or_none()?.ok_or(state("読んだ中身"))?)
                };
                needs::heap_free(ctx, at)?;
                Ok(Self::close(file, outcome))
            }
            Self::Close(outcome) => Ok(Step::Done(outcome)),
        }
    }
}

/// D3DReadFileToBlob の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Loading {
    /// 出力先。
    #[save(1)]
    out: Va,
    /// 読み込み。
    #[save(2)]
    reading: Reading,
}

impl Loading {
    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: [`Reading::returned`] の拒むもの
    /// - 後: 次の呼び出しか、関数の答え @test(sake::guests d3dfiles::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    pub(super) fn returned(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        let step = self.reading.returned(ctx, result, contents)?;
        load(ctx, self.out, step)
    }
}

/// D3DReadFileToBlob を `step` へ進める。
///
/// # 契約
/// - 拒む: 作れない ID3DBlob なら `End`。出力先に書けなければ access violation
/// - 後: 読み終えたら ID3DBlob と S_OK、失敗なら Win32 のエラーの HRESULT で出力先は元のまま @test(sake::guests d3dfiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: 出力先はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, Step) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, step: Step) -> Result<Reply, End> {
    match step {
        Step::Call(target, args, reading) => call(ctx, target, args, Task::Load(Loading { out, reading })),
        Step::Done(Ok(bytes)) => Ok(match blob::put(ctx, out, &bytes)? {
            Ok(()) => Reply::Return(S_OK),
            Err(reply) => reply,
        }),
        Step::Done(Err(error)) => Ok(Reply::Return(failure(error))),
    }
}

/// D3DReadFileToBlob — ファイルの中身の ID3DBlob。
///
/// # 契約
/// - 拒む: [`load`] の拒むもの
/// - 後: 読む者だけを許して開き、全体を読む。最後のエラーは CreateFileW の決めたもの @test(sake::guests d3dfiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, Va)) -> Result<Reply, End>)]
fn read_file_to_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (name, out): (Va, Va)) -> Result<Reply, End> {
    load(ctx, out, Reading::start(Name::Wide(name.get())))
}

/// D3DWriteBlobToFile の待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Writing {
    /// CreateFileW。
    #[save(1)]
    Open,
    /// GetBufferSize。
    #[save(2)]
    Size,
    /// GetBufferPointer。
    #[save(3)]
    Pointer {
        /// 中身の大きさ。
        #[save(1)]
        size: u32,
    },
    /// WriteFile。
    #[save(4)]
    Write,
    /// CloseHandle。
    #[save(5)]
    Close {
        /// 関数の答え。
        #[save(1)]
        answer: u32,
    },
}

/// D3DWriteBlobToFile の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Saving {
    /// 書く ID3DBlob。
    #[save(1)]
    blob: u32,
    /// 開いたファイル。
    #[save(2)]
    file: u32,
    /// 待っていること。
    #[save(3)]
    writing: Writing,
}

impl Saving {
    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: ID3DBlob の表が読めなければ access violation
    /// - 後: 開いてから ID3DBlob の方法を呼び、書いて閉じる。開けなければ Win32 のエラーの HRESULT @test(sake::guests d3dfiles::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32) -> Result<Reply, End>)]
    pub(super) fn returned(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32) -> Result<Reply, End> {
        let Self { blob, file, writing } = self;
        let (file, target, args, writing) = match writing {
            Writing::Open if result == INVALID_HANDLE => return Ok(Reply::Return(failure(needs::last_error(ctx)?))),
            Writing::Open => match ctx.method_at(blob, GET_BUFFER_SIZE)? {
                Ok(target) => (result, Target::At(target), vec![Arg::Value(blob)], Writing::Size),
                Err(reply) => return Ok(reply),
            },
            Writing::Size => match ctx.method_at(blob, GET_BUFFER_POINTER)? {
                Ok(target) => (file, Target::At(target), vec![Arg::Value(blob)], Writing::Pointer { size: result }),
                Err(reply) => return Ok(reply),
            },
            Writing::Pointer { size } => {
                let args = vec![Arg::Value(file), Arg::Value(result), Arg::Value(size), Arg::Block(vec![0; 4]), Arg::Value(0)];
                (file, Target::Kernel("WriteFile"), args, Writing::Write)
            }
            Writing::Write => {
                let answer = if result == 0 { failure(needs::last_error(ctx)?) } else { S_OK };
                (file, Target::Kernel("CloseHandle"), vec![Arg::Value(file)], Writing::Close { answer })
            }
            Writing::Close { answer } => return Ok(Reply::Return(answer)),
        };
        call(ctx, target, args, Task::Save(Self { blob, file, writing }))
    }
}

/// D3DWriteBlobToFile — ID3DBlob の中身をファイルに書く。
///
/// # 契約
/// - 拒む: [`Saving::returned`] の拒むもの
/// - 後: `overwrite` が 0 なら新しいファイルだけに、他はどのファイルにも、読む者だけを許して開いて書く。最後のエラーは CreateFileW の決めたもの @test(sake::guests d3dfiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Bool32)) -> Result<Reply, End>)]
fn write_blob_to_file(ctx: &mut Ctx<'_, '_, D3dcompiler>, (blob, name, overwrite): (ComObject, Va, Bool32)) -> Result<Reply, End> {
    let disposition = if overwrite.0 == 0 { CREATE_NEW } else { CREATE_ALWAYS };
    let (target, args) = opening(Name::Wide(name.get()), WRITE, disposition);
    call(ctx, target, args, Task::Save(Saving { blob: blob.0, file: INVALID_HANDLE, writing: Writing::Open }))
}
