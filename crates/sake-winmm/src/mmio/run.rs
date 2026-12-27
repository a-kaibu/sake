//! mmio の関数を進める: [`Machine`] の頼むことを行い、呼び手の手続きと kernel32 の関数はゲストの呼び出しとして待つ。

mod perform;
use self::perform::{Performed, text, placed, perform};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::{Reply, state};

use super::super::Winmm;
use super::super::api::write_word;
use super::super::needs::{self};
use super::Opened;
use sake_winmm_core::mmio::{File, INFO_WORDS};
use super::machine::Machine;
use super::opening::{ASKING, PARSE};
use super::want::{Answer, DONE, Device, Disk, First, Operation, Stop, Want};

/// 名前の入れ物の大きさ (MAX_PATH)。
const NAME_ROOM: u32 = 260;
/// MMIOINFO の wErrorRet の位置。
const ERROR_RET_AT: u32 = 12;

/// mmioOpen の引数のうち、終わるまで要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Asked {
    /// MMIOINFO の番地 (NULL は 0)。
    #[save(1)]
    pub(super) info: u32,
    /// 名前の番地 (NULL は 0)。
    #[save(2)]
    pub(super) name: u32,
    /// UTF-16 の名前か。
    #[save(3)]
    pub(super) wide: bool,
}

/// 進めている関数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// HMMIO。
    #[save(1)]
    pub(super) handle: u32,
    /// 中身を持つもの。
    #[save(2)]
    pub(super) device: Device,
    /// 関数。
    #[save(3)]
    pub(super) operation: Operation,
    /// 初めの状態。
    #[save(4)]
    pub(super) start: File,
    /// 覚えた答え。
    #[save(5)]
    pub(super) past: Vec<Answer>,
    /// 開いているファイルの名前 (終わりの 0 を含めない ANSI のバイト)。
    #[save(6)]
    pub(super) name: Vec<u8>,
    /// 開く関数の引数。
    #[save(7)]
    pub(super) asked: Option<Asked>,
    /// 待っていることと、待つ前の状態。
    #[save(8)]
    pub(super) waiting: Option<(Want, File)>,
}

impl Job {
    /// 関数の名前。
    ///
    /// # 契約
    /// - 後: 進めている関数の名前。mmioOpen は渡された名前の形で A か W @test(sake::guests mmiofile::the_default_host_matches_windows)
    fn api(&self) -> &'static str {
        if self.asked.is_some_and(|asked| asked.wide) { "mmioOpenW" } else { self.operation.api() }
    }
}

/// 関数 `job` を、終わるかゲストの関数の戻りを待つまで進める。
///
/// # 契約
/// - 拒む: [`Machine`] の扱わない使い方、[`perform`] の拒むものは `Unsupported`
/// - 後: 終われば関数の値 ([`finish`])、待つならゲストの呼び出し。待つ間の状態は表に置く @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Job) -> Result<Reply, End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Winmm>, mut job: Job) -> Result<Reply, End> {
    loop {
        let mut machine = Machine::new(job.start, job.device, &job.past);
        let outcome = machine.run(job.operation);
        let file = machine.file;
        match outcome {
            Ok(value) => return finish(ctx, &job, file, value),
            Err(Stop::Refuse(case)) => return Err(unsupported(job.api(), case)),
            Err(Stop::Again) => {
                job.start = file;
                job.past.clear();
            }
            Err(Stop::Want(want)) => match perform(ctx, &mut job, &file, want)? {
                Performed::Done(answer) => job.past.push(answer),
                Performed::Calls { target, args } => {
                    if job.asked.is_none() {
                        ctx.dll_mut().mmio.open.insert(job.handle, Opened { file, device: job.device });
                    }
                    job.waiting = Some((want, file));
                    return Ok(leaf::call(ctx, target, args, &job));
                }
            },
        }
    }
}

/// 待っていたゲストの関数が `result` で戻った続き。`contents` は渡した中身を読み戻したもの。
///
/// # 契約
/// - 拒む: 待っていない続きなら `End`。待つ間に手続きが同じ HMMIO を使っていれば `MmioChangedByProcedure`。[`advance`] の拒むもの
/// - 後: 手続きの値と返った MMIOINFO、または kernel32 の値と読み書きした数を答えとして覚え、[`advance`] で進める @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, job — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Job, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in super::super) fn returned(ctx: &mut Ctx<'_, '_, Winmm>, mut job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let (want, kept) = job.waiting.take().ok_or(state("mmio の待っていない続き"))?;
    if job.asked.is_none() && ctx.dll().mmio.open.get(&job.handle) != Some(&Opened { file: kept, device: job.device }) {
        return Err(unsupported(job.api(), WinmmCase::MmioChangedByProcedure));
    }
    let mut answer = Answer::one(result);
    match want {
        Want::Message { first, .. } => {
            let mut words = [0u32; INFO_WORDS];
            let info = contents.first().ok_or(state("手続きに渡した MMIOINFO"))?;
            for (word, bytes) in words.iter_mut().zip(info.as_chunks::<4>().0) {
                *word = u32::from_le_bytes(*bytes);
            }
            answer.file = Some(File::from_words(words));
            if first == First::Name
                && let Some(name) = contents.get(1)
            {
                job.name = text(name);
            }
        }
        Want::Disk(Disk::Read { .. } | Disk::Write { .. }) => {
            let count = contents.last().and_then(|bytes| bytes.first_chunk::<4>()).ok_or(state("読み書きした数"))?;
            answer.words = [result, u32::from_le_bytes(*count), 0, 0, 0];
        }
        Want::Disk(Disk::FullName) => {
            if result >= NAME_ROOM {
                return Err(unsupported(job.api(), WinmmCase::MmioNameTooLong));
            }
            if result != 0 {
                job.name = text(contents.last().ok_or(state("完全な名前"))?);
            }
        }
        Want::Disk(Disk::Open(_) | Disk::Attributes | Disk::Delete | Disk::Seek { .. } | Disk::Close { .. }) => {}
        Want::Copy { .. } | Want::Load { .. } | Want::Store { .. } | Want::Tell { .. } | Want::Allocate { .. } | Want::Resize { .. } | Want::Free { .. } | Want::Error(_) | Want::Search => {
            return Err(state("mmio の待たない頼み"));
        }
    }
    job.past.push(answer);
    advance(ctx, job)
}

/// 値 `value` と状態 `file` で終わった関数 `job` の答え。
///
/// # 契約
/// - 拒む: [`opened`] の拒むもの
/// - 後: 開く関数は [`opened`]。0 で終わった mmioClose はファイルを表から除く。他は状態を表に置いて値を返す @test(sake::guests mmiofail::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &Job, File, u32) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Winmm>, job: &Job, file: File, value: u32) -> Result<Reply, End> {
    if let Some(asked) = job.asked {
        return opened(ctx, job, asked, file, value);
    }
    let open = &mut ctx.dll_mut().mmio.open;
    if matches!(job.operation, Operation::Close { .. }) && value == DONE {
        open.remove(&job.handle);
    } else {
        open.insert(job.handle, Opened { file, device: job.device });
    }
    Ok(Reply::Return(value))
}

/// 開く関数の答え。`value` は 0 か mmio のエラー。
///
/// # 契約
/// - 拒む: 書けない MMIOINFO か名前は `Unsupported`
/// - 後: `value` を wErrorRet に書く。0 でなければ NULL。調べる・消す・完全な名前にする旗なら 1 で、完全な名前は名前の入れ物に書く。他は HMMIO を渡す @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows) @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — wErrorRet を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &Job, Asked, File, u32) -> Result<Reply, End>)]
fn opened(ctx: &mut Ctx<'_, '_, Winmm>, job: &Job, asked: Asked, file: File, value: u32) -> Result<Reply, End> {
    const ASKED: u32 = 1;
    let api = job.api();
    if asked.info != 0 && !write_word(ctx.process(), ctx.env(), asked.info.wrapping_add(ERROR_RET_AT), value)? {
        return Err(unsupported(api, WinmmCase::UnwritableMmioInfo));
    }
    if value != DONE {
        return Ok(Reply::Return(0));
    }
    if job.start.flags & ASKING == 0 {
        ctx.dll_mut().mmio.open.insert(job.handle, Opened { file, device: job.device });
        return Ok(Reply::Return(job.handle));
    }
    if job.start.flags & PARSE != 0 && (asked.wide || job.device == Device::Disk) {
        let bytes = if asked.wide { needs::wide_text(ctx, &job.name).ok_or(unsupported(api, WinmmCase::UnmeasuredAnsiName))? } else { placed(&job.name, 0) };
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(asked.name), &bytes).or_unsupported(api, WinmmCase::UnwritableBuffer)?;
    }
    Ok(Reply::Return(ASKED))
}
