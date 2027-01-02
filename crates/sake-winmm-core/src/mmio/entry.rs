//! 名前を読む mmio の関数: mmioOpen と mmioStringToFOURCC。初めての呼び出しの最後のエラーは、読めない名前の例外より先に変える。

use std::marker::PhantomData;
use sake_winapi::encoding::{Letters, Encoding};
use sake_kernel32_core::codepage::{self, CodePage, western_fit};
use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::MmioInfoAt;
use sake_winapi::step::{Answer as Done, Halt, Operation, Step};

use super::fourcc::fourcc;
use super::procs::{DISK, MEMORY, extension};
use super::run::{self, Asked, Before, Handling, Job, Next, Reach, Reached, refused};
use super::table::Hmmio;
use super::want::{Call, Device};
use super::{ALLOCATED, ASKING, File, INFO_WORDS, MmioCase, info as layout};

#[cfg(test)]
mod tests;

/// 名前の文字の最も多い数 (MAX_PATH から終わりの 0 を引いた数) と、終わりの 0 を読む分。
const NAME_LIMIT: usize = 260;
/// mmioStringToFOURCC の MMIO_TOUPPER。
const MMIO_TOUPPER: u32 = 0x10;
/// mmioOpen の測った旗: 読み書き・作る・共有の仕方・完全な名前にする・消す・調べる・入れ物の確保。
const MEASURED: u32 = 0x3 | 0x1000 | 0x70 | ASKING | ALLOCATED;

/// 名前の引数のバイト。`encoding` が W なら UTF-16 を読んで ANSI にする。
///
/// # 契約
/// - 拒む: MAX_PATH を超える名前、ANSI にできない名前
/// - 後: 終わりの 0 を含まないバイト @test(prop_names_are_read_as_ansi) @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない番地か、扱わない名前。
pub fn read_name(guest: &mut Guest<'_>, at: Va, encoding: Encoding, code_page: CodePage) -> Result<Vec<u8>, Halt> {
    if encoding == Encoding::Ansi {
        return guest.c_string(at, NAME_LIMIT)?.ok_or_else(|| refused(MmioCase::NameOverMaxPath));
    }
    let units = guest.wide_string(at, NAME_LIMIT)?.ok_or_else(|| refused(MmioCase::NameOverMaxPath))?;
    match code_page {
        CodePage::Western => Ok(units.iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => codepage::ansi(&units, code_page).ok_or_else(|| refused(MmioCase::UnmeasuredAnsiName)),
    }
}

/// mmioOpenA (`L` が [`Ansi`](sake_winapi::args::Ansi)) と mmioOpenW の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// 名前の番地 (NULL は 0)。
    name: u32,
    /// MMIOINFO の番地 (NULL は 0)。
    info: u32,
    /// fdwOpen。
    flags: u32,
}

/// [`Open`] の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 最後のエラーを 0 にした後。
    First(Opening),
    /// 進めている。
    Running(Box<Job>),
}

/// mmioOpenA と mmioOpenW。
///
/// # 契約
/// - 拒む: 測っていない旗、読めない MMIOINFO、[`choose`] の拒むもの、調べる・消す・完全な名前にする旗のメモリのファイル、HMMIO の値の使い切り
/// - 後: 手続きを決めて開く。読めない名前は access violation @test(prop_names_are_read_as_ansi) @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
pub struct Open<L>(PhantomData<L>);

impl<L: Letters> Operation for Open<L> {
    type Args = (Va, MmioInfoAt, Flags);
    type State<'a> = Handling<'a>;
    type Ask = Reach;
    type Next = Stage;

    fn start(mut state: Handling<'_>, (name, info, flags): Self::Args) -> Result<Step<Reach, Stage>, Halt> {
        if flags.0 & !MEASURED != 0 {
            return Err(refused(MmioCase::OtherMmioFlags));
        }
        let opening = Opening { name: name.get(), info: info.at().get(), flags: flags.0 };
        if state.mmio.first_use() {
            return Ok(Step::Ask(Reach::Error(WinError::SUCCESS), Stage::First(opening)));
        }
        running(open(&mut state, opening, L::ENCODING))
    }

    fn resume(mut state: Handling<'_>, stage: Stage, reached: Reached) -> Result<Step<Reach, Stage>, Halt> {
        match stage {
            Stage::First(opening) => running(open(&mut state, opening, L::ENCODING)),
            Stage::Running(job) => running(run::resume(&mut state, *job, reached)),
        }
    }
}

/// 進め方の次の一手を、[`Open`] の次の一手にする。
fn running(next: Next) -> Result<Step<Reach, Stage>, Halt> {
    Ok(match next? {
        Step::Done(answer) => Step::Done(answer),
        Step::Ask(reach, job) => Step::Ask(reach, Stage::Running(Box::new(job))),
    })
}

/// MMIOINFO と名前を読み、手続きを決めて開き始める。
fn open(state: &mut Handling<'_>, Opening { name, info, flags }: Opening, encoding: Encoding) -> Next {
    let mut file = if info == 0 { File::from_words([0; INFO_WORDS]) } else { layout::read(&mut state.guest, Va::new(info), state.word)? };
    file.flags = flags;
    file.buffer_at = 0;
    file.disk_at = 0;
    let text = if name == 0 { Vec::new() } else { read_name(&mut state.guest, Va::new(name), encoding, state.code_page)? };
    let (device, before) = choose(state, &mut file, &text)?;
    if device == Device::Memory && flags & ASKING != 0 {
        return Err(refused(MmioCase::OtherMmioOpen));
    }
    let Hmmio(handle) = state.mmio.issue().ok_or_else(|| refused(MmioCase::MmioHandlesExhausted))?;
    let asked = Some(Asked { info, name, encoding });
    let call = Call::Open { named: name != 0 };
    run::advance(state, Job { handle, device, call, start: file, past: Vec::new(), name: text, asked, waiting: None, before })
}

/// 開くファイル `file` と名前 `name` の、中身を持つものと、その前に済ませることを決める。
///
/// # 契約
/// - 拒む: ASCII でない拡張子、拡張子が 'MEM ' か 'DOS ' になる名前 (Windows で測っていない)
/// - 後: 渡された手続き、符号の手続き (据えたものが先、次に 'MEM ' と 'DOS ')、名前の `+` の前の拡張子の手続き、どれも無ければ (据えていない符号も) kernel32 のファイル。決めた手続きと、渡されなかった符号を `file` に置く @test(prop_names_are_read_as_ansi) @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
fn choose(state: &mut Handling<'_>, file: &mut File, name: &[u8]) -> Result<(Device, Before), Halt> {
    let mut before = Before::default();
    if file.procedure != 0 {
        return Ok((Device::Guest(file.procedure), before));
    }
    if file.code == 0 {
        file.code = DISK;
        if let Some(extension) = extension(name) {
            if !extension.is_ascii() {
                return Err(refused(MmioCase::NonAsciiFourcc));
            }
            if state.mmio.first_raise() {
                before.errors.push(WinError::SXS_KEY_NOT_FOUND);
            }
            let code = fourcc(extension, true);
            if code == MEMORY || code == DISK {
                return Err(refused(MmioCase::OtherMmioOpen));
            }
            if state.mmio.procedures.find(code).is_some() {
                file.code = code;
            }
        }
    }
    if let Some(procedure) = state.mmio.procedures.find(file.code) {
        file.procedure = procedure;
        return Ok((Device::Guest(procedure), before));
    }
    let memory = file.code == MEMORY;
    before.gate = Some(memory);
    Ok((if memory { Device::Memory } else { Device::Disk }, before))
}

/// mmioStringToFOURCCA (`L` が [`Ansi`](sake_winapi::args::Ansi)) と mmioStringToFOURCCW の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Spelling {
    /// 名前の番地。
    text: u32,
    /// 大文字にするか。
    upper: bool,
}

/// mmioStringToFOURCCA と mmioStringToFOURCCW。
///
/// # 契約
/// - 拒む: 0・MMIO_TOUPPER 以外の旗、NULL か MAX_PATH を超える名前、ANSI にできない名前、ASCII でない名前 (W は大文字にするときだけ)
/// - 後: [`fourcc`]。大文字にする空でない名前を初めて扱えば最後のエラーは ERROR_SXS_KEY_NOT_FOUND。読めない名前は access violation @test(prop_fourccs_are_spelled) @test(sake::guests mmiofirst::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
pub struct StringToFourcc<L>(PhantomData<L>);

impl<L: Letters> Operation for StringToFourcc<L> {
    type Args = (Va, Flags);
    type State<'a> = Handling<'a>;
    type Ask = Reach;
    type Next = Spelling;

    fn start(mut state: Handling<'_>, (text, flags): Self::Args) -> Result<Step<Reach, Spelling>, Halt> {
        if flags.0 & !MMIO_TOUPPER != 0 {
            return Err(refused(MmioCase::OtherMmioFlags));
        }
        let spelling = Spelling { text: text.get(), upper: flags.0 != 0 };
        if state.mmio.first_use() {
            return Ok(Step::Ask(Reach::Error(WinError::SUCCESS), spelling));
        }
        spell(&mut state, spelling, L::ENCODING)
    }

    fn resume(mut state: Handling<'_>, spelling: Spelling, _: Reached) -> Result<Step<Reach, Spelling>, Halt> {
        spell(&mut state, spelling, L::ENCODING)
    }
}

/// 名前を読んで FOURCC を答える。
fn spell(state: &mut Handling<'_>, Spelling { text, upper }: Spelling, encoding: Encoding) -> Result<Step<Reach, Spelling>, Halt> {
    if text == 0 {
        return Err(refused(MmioCase::NullName));
    }
    let text = read_name(&mut state.guest, Va::new(text), encoding, state.code_page)?;
    if !text.is_ascii() && (encoding == Encoding::Ansi || upper) {
        return Err(refused(MmioCase::NonAsciiFourcc));
    }
    let raised = upper && !text.is_empty() && state.mmio.first_raise();
    let error = if raised { Some(WinError::SXS_KEY_NOT_FOUND) } else { None };
    Ok(Step::Done(Done { error, ..Done::new(fourcc(&text, upper)) }))
}
