//! mmio の関数を進める: [`Machine`] の頼むことのうち、ゲストのメモリで済むものはここで行い、呼び手の手続き・kernel32 の関数・
//! プロセスのヒープ・最後のエラーは [`Reach`] でシェルに頼む。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer as Done, Ask, Halt, Step, refuse_fault};

use super::machine::Machine;
use super::perform::{Performed, perform, placed, text};
use super::table::{Hmmio, Mmio, Opened};
use super::want::{Answer, Call, DONE, Device, Disk, First, Stop, Want};
use super::{ASKING, File, INFO_WORDS, MmioCase, PARSE};

#[cfg(test)]
mod tests;

/// 名前の入れ物の大きさ (MAX_PATH)。
pub const NAME_ROOM: u32 = 260;
/// MMIOINFO の wErrorRet の位置。
const ERROR_RET_AT: u32 = 12;

/// mmio の関数の借りる状態。
pub struct Handling<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// mmio の状態。
    pub mmio: &'a mut Mmio,
    /// プロセスの ANSI のコードページ。
    pub code_page: CodePage,
}

/// kernel32 の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// CreateFileA。
    CreateFile,
    /// GetFileAttributesA。
    GetFileAttributes,
    /// DeleteFileA。
    DeleteFile,
    /// GetFullPathNameA。
    GetFullPathName,
    /// ReadFile。
    ReadFile,
    /// WriteFile。
    WriteFile,
    /// SetFilePointer。
    SetFilePointer,
    /// CloseHandle。
    CloseHandle,
}

impl Kernel {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: kernel32 の書き出す名前 @test(prop_kernel_names_are_the_exported_names)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kernel::CreateFile => "CreateFileA",
            Kernel::GetFileAttributes => "GetFileAttributesA",
            Kernel::DeleteFile => "DeleteFileA",
            Kernel::GetFullPathName => "GetFullPathNameA",
            Kernel::ReadFile => "ReadFile",
            Kernel::WriteFile => "WriteFile",
            Kernel::SetFilePointer => "SetFilePointer",
            Kernel::CloseHandle => "CloseHandle",
        }
    }
}

/// プロセスのヒープへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// この大きさを取る。
    Take(u32),
    /// `at` のブロックを `size` バイトにする。
    Resize {
        /// 番地。
        at: u32,
        /// 新しい大きさ。
        size: u32,
    },
    /// 放す。
    Free(u32),
}

/// シェルに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 呼び手の手続きを呼ぶ。
    Procedure(Invoke),
    /// kernel32 の関数を呼ぶ。
    Kernel {
        /// 関数。
        function: Kernel,
        /// 引数。
        args: Vec<Argument>,
    },
    /// winmm の中の 'MEM ' か 'DOS ' の手続きの番地。
    Gate {
        /// 'MEM ' の手続きか。
        memory: bool,
    },
    /// プロセスのヒープ。
    Heap(Block),
    /// 最後のエラーを変える。
    Error(WinError),
    /// 名前のファイルを探す。無ければ最後のエラーを無い訳にする。
    Search(Vec<u8>),
}

/// [`Reach`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reached {
    /// 呼んだ関数の戻り。
    Returned(Returned),
    /// 手続きの番地。
    Gate(u32),
    /// 取ったか伸ばしたブロック (取れなければ 0)。
    Block(u32),
    /// ブロックを放せたか。
    Freed(bool),
    /// 最後のエラーを変えた。
    Set,
    /// 見つけた完全な名前か、無い訳。
    Found(Result<Vec<u8>, WinError>),
}

impl Ask for Reach {
    type Reply = Reached;
}

/// mmioOpen の引数のうち、終わるまで要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// MMIOINFO の番地 (NULL は 0)。
    pub info: u32,
    /// 名前の番地 (NULL は 0)。
    pub name: u32,
    /// UTF-16 の名前か。
    pub wide: bool,
}

/// 進めている関数の前に済ませること。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Before {
    /// 変える最後のエラー (順に)。
    pub(super) errors: Vec<WinError>,
    /// 尋ねる winmm の中の手続き ('MEM ' か)。
    pub(super) gate: Option<bool>,
}

/// 進めている関数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// HMMIO。
    pub(super) handle: u32,
    /// 中身を持つもの。
    pub(super) device: Device,
    /// 関数。
    pub(super) call: Call,
    /// 初めの状態。
    pub(super) start: File,
    /// 覚えた答え。
    pub(super) past: Vec<Answer>,
    /// 開いているファイルの名前 (終わりの 0 を含めない ANSI のバイト)。
    pub(super) name: Vec<u8>,
    /// 開く関数の引数。
    pub(super) asked: Option<Asked>,
    /// 待っていることと、待つ前の状態。
    pub(super) waiting: Option<(Want, File)>,
    /// 関数の前に済ませること。
    pub(super) before: Before,
}

impl Job {
    /// ファイル `opened` (番号 `handle`) の関数 `call`。
    pub(super) const fn on(handle: u32, call: Call, opened: Opened, before: Before) -> Job {
        Job { handle, device: opened.device, call, start: opened.file, past: Vec::new(), name: Vec::new(), asked: None, waiting: None, before }
    }
}

/// 関数の次の一手。
pub(super) type Next = Result<Step<Reach, Job>, Halt>;

/// 扱わない使い方。
pub(super) fn refused(case: MmioCase) -> Halt {
    Halt::Refused(case.into())
}

/// 関数 `job` を、終わるかシェルの頼みを待つまで進める。
///
/// # 契約
/// - 拒む: [`Machine`] の扱わない使い方と [`perform`] の拒むもの
/// - 後: 終われば関数の値 ([`finish`])、待つなら頼み。待つ間の状態は表に置く @test(prop_a_seek_answers_the_position) @test(sake::guests mmiostep::the_default_host_matches_windows)
pub(super) fn advance(state: &mut Handling<'_>, mut job: Job) -> Next {
    if !job.before.errors.is_empty() {
        let error = job.before.errors.remove(0);
        return Ok(Step::Ask(Reach::Error(error), job));
    }
    if let Some(memory) = job.before.gate {
        return Ok(Step::Ask(Reach::Gate { memory }, job));
    }
    loop {
        let mut machine = Machine::new(job.start, job.device, &job.past);
        let outcome = machine.run(job.call);
        let file = machine.file;
        match outcome {
            Ok(value) => return finish(state, &job, file, value),
            Err(Stop::Refuse(case)) => return Err(refused(case)),
            Err(Stop::Again) => {
                job.start = file;
                job.past.clear();
            }
            Err(Stop::Want(want)) => match perform(state, &job, &file, want)? {
                Performed::Done(answer) => job.past.push(answer),
                Performed::Reach(reach) => {
                    if job.asked.is_none() && matches!(reach, Reach::Procedure(_) | Reach::Kernel { .. }) {
                        state.mmio.keep(Hmmio(job.handle), Opened { file, device: job.device });
                    }
                    job.waiting = Some((want, file));
                    return Ok(Step::Ask(reach, job));
                }
            },
        }
    }
}

/// 頼みが `reached` で済んだ続き。
///
/// # 契約
/// - 拒む: 待っていない続きは壊れた状態。待つ間に手続きが同じ HMMIO を使っていれば `MmioChangedByProcedure`、放せない入れ物は `MmioBufferUnavailable`。[`advance`] の拒むもの
/// - 後: 手続きの値と返った MMIOINFO、または kernel32 の値と読み書きした数を答えとして覚え、[`advance`] で進める @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
pub(super) fn resume(state: &mut Handling<'_>, mut job: Job, reached: Reached) -> Next {
    if job.waiting.is_none() {
        return before(state, job, reached);
    }
    let (want, kept) = job.waiting.take().ok_or(MmioCase::MmioChangedByProcedure).map_err(refused)?;
    let outside = matches!(reached, Reached::Returned(_));
    if outside && job.asked.is_none() && state.mmio.opened(Hmmio(job.handle)) != Ok(Some(Opened { file: kept, device: job.device })) {
        return Err(refused(MmioCase::MmioChangedByProcedure));
    }
    let answer = answered(&mut job, want, reached)?;
    job.past.push(answer);
    advance(state, job)
}

/// 関数の前の頼みが済んだ続き。
fn before(state: &mut Handling<'_>, mut job: Job, reached: Reached) -> Next {
    if let Reached::Gate(procedure) = reached {
        job.before.gate = None;
        job.start.procedure = procedure;
    }
    advance(state, job)
}

/// 頼み `want` の済み方 `reached` を、進み方の答えにする。
fn answered(job: &mut Job, want: Want, reached: Reached) -> Result<Answer, Halt> {
    Ok(match reached {
        Reached::Block(block) => Answer::one(block),
        Reached::Freed(true) | Reached::Set | Reached::Found(Err(_)) => Answer::one(0),
        Reached::Freed(false) => return Err(refused(MmioCase::MmioBufferUnavailable)),
        Reached::Gate(procedure) => Answer::one(procedure),
        Reached::Found(Ok(found)) => {
            job.name = found;
            Answer::one(1)
        }
        Reached::Returned(returned) => answered_call(job, want, &returned)?,
    })
}

/// 呼んだ関数の戻り `returned` を答えにする。
fn answered_call(job: &mut Job, want: Want, returned: &Returned) -> Result<Answer, Halt> {
    let mut answer = Answer::one(returned.value);
    let missing = || refused(MmioCase::MmioChangedByProcedure);
    match want {
        Want::Message { first, .. } => {
            let mut words = [0u32; INFO_WORDS];
            let info = returned.blocks.first().ok_or_else(missing)?;
            for (word, bytes) in words.iter_mut().zip(info.as_chunks::<4>().0) {
                *word = u32::from_le_bytes(*bytes);
            }
            answer.file = Some(File::from_words(words));
            if first == First::Name
                && let Some(name) = returned.blocks.get(1)
            {
                job.name = text(name);
            }
        }
        Want::Disk(Disk::Read { .. } | Disk::Write { .. }) => {
            let count = returned.blocks.last().and_then(|bytes| bytes.first_chunk::<4>()).ok_or_else(missing)?;
            answer.words = [returned.value, u32::from_le_bytes(*count), 0, 0, 0];
        }
        Want::Disk(Disk::FullName) => {
            if returned.value >= NAME_ROOM {
                return Err(refused(MmioCase::MmioNameTooLong));
            }
            if returned.value != 0 {
                job.name = text(returned.blocks.last().ok_or_else(missing)?);
            }
        }
        Want::Disk(Disk::Open(_) | Disk::Attributes | Disk::Delete | Disk::Seek { .. } | Disk::Close { .. }) => {}
        Want::Copy { .. } | Want::Load { .. } | Want::Store { .. } | Want::Tell { .. } | Want::Allocate { .. } | Want::Resize { .. } | Want::Free { .. } | Want::Error(_) | Want::Search => return Err(missing()),
    }
    Ok(answer)
}

/// 値 `value` と状態 `file` で終わった関数 `job` の答え。
///
/// # 契約
/// - 拒む: [`opened`] の拒むもの
/// - 後: 開く関数は [`opened`]。0 で終わった mmioClose はファイルを表から除く。他は状態を表に置いて値を返す @test(prop_a_seek_answers_the_position) @test(sake::guests mmiofail::the_default_host_matches_windows)
fn finish(state: &mut Handling<'_>, job: &Job, file: File, value: u32) -> Next {
    if let Some(asked) = job.asked {
        return opened(state, job, asked, file, value);
    }
    if matches!(job.call, Call::Close { .. }) && value == DONE {
        state.mmio.forget(Hmmio(job.handle));
    } else {
        state.mmio.keep(Hmmio(job.handle), Opened { file, device: job.device });
    }
    Ok(Step::Done(Done::new(value)))
}

/// 開く関数の答え。`value` は 0 か mmio のエラー。
///
/// # 契約
/// - 拒む: 書けない MMIOINFO か名前
/// - 後: `value` を wErrorRet に書く。0 でなければ NULL。調べる・消す・完全な名前にする旗なら 1 で、完全な名前は名前の入れ物に書く。他は HMMIO を渡す @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows) @test(sake::guests mmioproc::the_default_host_matches_windows)
fn opened(state: &mut Handling<'_>, job: &Job, asked: Asked, file: File, value: u32) -> Next {
    const ASKED: u32 = 1;
    if asked.info != 0 {
        refuse_fault(state.guest.write(Va::new(asked.info.wrapping_add(ERROR_RET_AT)), &value.to_le_bytes()), MmioCase::UnwritableMmioInfo)?;
    }
    if value != DONE {
        return Ok(Step::Done(Done::new(0)));
    }
    if job.start.flags & ASKING == 0 {
        state.mmio.keep(Hmmio(job.handle), Opened { file, device: job.device });
        return Ok(Step::Done(Done::new(job.handle)));
    }
    if job.start.flags & PARSE != 0 && (asked.wide || job.device == Device::Disk) {
        let bytes = if asked.wide { wide_name(&job.name, state.code_page)? } else { placed(&job.name, 0) };
        refuse_fault(state.guest.write(Va::new(asked.name), &bytes), MmioCase::UnwritableBuffer)?;
    }
    Ok(Step::Done(Done::new(ASKED)))
}

/// ANSI の名前 `name` の、終わりの 0 まで書ける UTF-16 のバイト。
fn wide_name(name: &[u8], code_page: CodePage) -> Result<Vec<u8>, Halt> {
    let units = codepage::wide(name, code_page).ok_or_else(|| refused(MmioCase::UnmeasuredAnsiName))?;
    let mut bytes = Vec::new();
    for unit in units.iter().chain([&0]) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    Ok(bytes)
}
