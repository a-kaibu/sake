//! mmio の関数を進める: [`Machine`] の頼むことを行い、呼び手の手続きと kernel32 の関数はゲストの呼び出しとして待つ。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::{Reply, state};

use super::super::Winmm;
use super::super::api::{read_words, write_word};
use super::super::needs::{self, Entry};
use super::Opened;
use super::file::{File, INFO_WORDS};
use super::machine::Machine;
use super::opening::{ASKING, PARSE};
use super::want::{Answer, DONE, Device, Disk, First, Operation, Source, Stop, Want};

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

/// 頼んだことを行った結果。
enum Performed {
    /// 済んだ。
    Done(Answer),
    /// ゲストの関数の戻りを待つ。
    Calls {
        /// 呼ぶ関数。
        target: u32,
        /// 引数。
        args: Vec<Arg>,
    },
}

/// 関数 `job` を、終わるかゲストの関数の戻りを待つまで進める。
///
/// # 契約
/// - 拒む: [`Machine`] の扱わない使い方、[`perform`] の拒むものは `Unsupported`
/// - 後: 終われば関数の値 ([`finish`])、待つならゲストの呼び出し。待つ間の状態は表に置く @test(sake::guests mmiostep::the_default_host_matches_windows)
/// - 変える: ctx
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
/// - 変える: ctx, job
/// - 失敗: 変えうる ctx, job — 途中まで進んで止まる
///
/// 篩型で絞らない: 値はどの値でも (覚えるだけ)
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

/// 0 で終わるバイト `bytes` の、0 の前まで。
///
/// # 契約
/// - 後: 初めの 0 の前のバイト。0 が無ければ全て @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (探すだけ)
fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|byte| *byte != 0).collect()
}

/// 名前 `name` の、終わりの 0 を含む中身。`room` の大きさまで 0 で埋める。
///
/// # 契約
/// - 後: 名前と一つ以上の 0。長さは `room` 以上 @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (足すだけ)
fn placed(name: &[u8], room: u32) -> Vec<u8> {
    let mut bytes = name.to_vec();
    bytes.push(0);
    if bytes.len() < sake::guest::host_len(room) {
        bytes.resize(sake::guest::host_len(room), 0);
    }
    bytes
}

/// 頼んだこと `want` を、今の状態 `file` で行うか、ゲストの関数の呼び出しにする。
///
/// # 契約
/// - 拒む: 読めないか書けないゲストの番地、放せない入れ物は `Unsupported`。kome の失敗は `End`
/// - 後: 行った答え。呼び手の手続きは MMIOINFO の写しと知らせと二つの引数で、kernel32 はその関数の引数で呼ぶ @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
/// - 変える: ctx, job
/// - 失敗: 変えうる ctx, job — 行う途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &mut Job, &File, Want) -> Result<Performed, End>)]
fn perform(ctx: &mut Ctx<'_, '_, Winmm>, job: &mut Job, file: &File, want: Want) -> Result<Performed, End> {
    let api = job.api();
    let answer = match want {
        Want::Copy { to, from, count } => {
            let len = sake::guest::host_len(count);
            let bytes = match from {
                Source::Guest(at) => abi::read_vec(ctx.process(), ctx.env(), Va::new(at), len).or_unsupported(api, WinmmCase::UnreadableMmioData)?,
                Source::Zero => vec![0; len],
            };
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &bytes).or_unsupported(api, WinmmCase::UnwritableBuffer)?;
            Answer::one(0)
        }
        Want::Load { at } => Answer { words: read_words::<5>(ctx.process(), ctx.env(), at)?.ok_or(unsupported(api, WinmmCase::UnreadableChunkInfo))?, file: None },
        Want::Store { at, value } => {
            if !write_word(ctx.process(), ctx.env(), at, value)? {
                return Err(unsupported(api, WinmmCase::UnwritableChunkInfo));
            }
            Answer::one(0)
        }
        Want::Tell { at } => {
            let words = sake::guest::le_bytes(&file.words(job.handle));
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &words).or_unsupported(api, WinmmCase::UnwritableMmioInfo)?;
            Answer::one(0)
        }
        Want::Allocate { size } => match ctx.heap_alloc(size)? {
            Some(block) => Answer::one(block),
            None => Answer::one(0),
        },
        Want::Resize { at, size } => match ctx.heap_resize(sake::win::geom::Span { start: at, len: size })? {
            Some(block) => Answer::one(block),
            None => Answer::one(0),
        },
        Want::Free { at } => {
            if !ctx.heap_free(at) {
                return Err(unsupported(api, WinmmCase::MmioBufferUnavailable));
            }
            Answer::one(0)
        }
        Want::Error(error) => {
            ctx.set_last_error(error)?;
            Answer::one(0)
        }
        Want::Search => match needs::find_file(ctx, api, &job.name)? {
            Ok(found) => {
                job.name = found;
                Answer::one(1)
            }
            Err(error) => {
                ctx.set_last_error(error)?;
                Answer::one(0)
            }
        },
        Want::Disk(disk) => {
            let (name, args) = kernel_call(&job.name, disk);
            return Ok(Performed::Calls { target: needs::entry(ctx, Entry::Kernel(name))?, args });
        }
        Want::Message { procedure, message, first, second } => {
            let first = match first {
                First::Value(value) => Arg::Value(value),
                First::Zero => Arg::Block(vec![0]),
                // UTF-16 の名前は、ANSI にした入れ物を渡す (guest/mmiowide.golden)。
                First::Name => match job.asked.filter(|asked| !asked.wide) {
                    Some(narrow) => Arg::Value(narrow.name),
                    None => Arg::Block(placed(&job.name, NAME_ROOM)),
                },
            };
            let info = Arg::Block(sake::guest::le_bytes(&file.words(job.handle)));
            return Ok(Performed::Calls { target: procedure, args: vec![info, Arg::Value(message), first, Arg::Value(second)] });
        }
    };
    Ok(Performed::Done(answer))
}

/// kernel32 に頼むこと `disk` の、関数の名前と引数。`file` は開いているファイルの名前。
///
/// # 契約
/// - 後: その関数の引数。読み書きした数と完全な名前を受ける入れ物は最後の中身 @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (並べるだけ)
fn kernel_call(file: &[u8], disk: Disk) -> (&'static str, Vec<Arg>) {
    const CREATE_ALWAYS: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    let name = || Arg::Block(placed(file, 0));
    let none = Arg::Value(0);
    let count_out = Arg::Block(vec![0; 4]);
    match disk {
        Disk::Open(opening) => {
            let disposition = if opening.create { CREATE_ALWAYS } else { OPEN_EXISTING };
            let args = vec![name(), Arg::Value(opening.access), Arg::Value(opening.share), none.clone(), Arg::Value(disposition), Arg::Value(ATTRIBUTE_NORMAL), none];
            ("CreateFileA", args)
        }
        Disk::Attributes => ("GetFileAttributesA", vec![name()]),
        Disk::Delete => ("DeleteFileA", vec![name()]),
        Disk::FullName => ("GetFullPathNameA", vec![name(), Arg::Value(NAME_ROOM), Arg::Block(placed(&[], NAME_ROOM)), none]),
        Disk::Read { handle, to, count } => ("ReadFile", vec![Arg::Value(handle), Arg::Value(to), Arg::Value(count), count_out, none]),
        Disk::Write { handle, from, count } => {
            let from = match from {
                Source::Guest(at) => Arg::Value(at),
                Source::Zero => Arg::Block(vec![0; sake::guest::host_len(count)]),
            };
            ("WriteFile", vec![Arg::Value(handle), from, Arg::Value(count), count_out, none])
        }
        Disk::Seek { handle, offset, origin } => ("SetFilePointer", vec![Arg::Value(handle), Arg::Value(offset), none, Arg::Value(origin)]),
        Disk::Close { handle } => ("CloseHandle", vec![Arg::Value(handle)]),
    }
}

/// 値 `value` と状態 `file` で終わった関数 `job` の答え。
///
/// # 契約
/// - 拒む: [`opened`] の拒むもの
/// - 後: 開く関数は [`opened`]。0 で終わった mmioClose はファイルを表から除く。他は状態を表に置いて値を返す @test(sake::guests mmiofail::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`opened`] の途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — wErrorRet を書いた後で止まる
///
/// 篩型で絞らない: 値はどの値でも (書くだけ)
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
