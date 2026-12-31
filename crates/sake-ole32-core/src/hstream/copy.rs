//! 流れの間の写しと大きさの変更 (CopyTo・SetSize)。

use sake_num::Clamped as _;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::STG_E_SEEKERROR;
use super::calls::HStreams;
use super::transfer::{Target, answered, claim, fill, grow, needs, pass, regrown, resized, taken};
use super::want::{Got, Want};
use crate::cases::Ole32Case;
use crate::guid::calls::S_OK;

/// CopyTo の段。
#[derive(Clone, Debug, Save)]
enum Stage {
    /// 読む元の中身の場所を頼んだ。
    Source,
    /// 書く先を伸ばす頼みをした。
    Growing {
        /// 読んだバイト。
        bytes: Vec<u8>,
        /// 新しい大きさ。
        size: u32,
        /// 読みで GlobalUnlock が最後のエラーを 0 にしたか。
        reset: bool,
    },
    /// 書く先の中身の場所を頼んだ。
    Sink {
        /// 読んだバイト。
        bytes: Vec<u8>,
        /// 読みで GlobalUnlock が最後のエラーを 0 にしたか。
        reset: bool,
    },
}

/// CopyTo の途中。
#[derive(Clone, Debug, Save)]
pub struct Copying {
    /// 読む元。
    from: u32,
    /// 書く先。
    to: u32,
    /// 頼んだバイト数。
    count: u32,
    /// 読んだ数の出力先。
    got: Va,
    /// 書いた数の出力先。
    put: Va,
    /// 段。
    stage: Stage,
}

/// 読んだ数と書いた数を 64 ビットで書く。
fn report(guest: &mut Guest<'_>, [got, put]: [Va; 2], len: u32) -> Result<(), Halt> {
    for out in [got, put] {
        refuse_fault(guest.write_optional_words(out, &[len, 0]), Ole32Case::UnwritableOut)?;
    }
    Ok(())
}

/// `IStream::CopyTo(this, pstm, cb, pcbRead, pcbWritten)`。
///
/// # 契約
/// - 拒む: どちらかが ole32 の流れでない、書けない出力先、伸ばせないブロックは `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 位置が終わりより先なら STG_E_SEEKERROR で 0 バイト。他は終わりまでの `count` (64 ビット) バイトまでを `to` の位置へ書き、元の位置をその分だけ進めて S_OK。同じ流れへの写しは、書いて進んだ位置をさらに進める。読んだ数と書いた数を (出力先が NULL でなければ) 64 ビットで書く @test(sake::guests olestream::the_default_host_matches_windows)
pub struct CopyTo;

impl Operation for CopyTo {
    type Args = (ComObject, Va, LargeInteger, Va, Va);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Copying;

    fn start(mut view: HStreams<'_>, (this, to, count, got, put): Self::Args) -> Result<Step<Want, Copying>, Halt> {
        let (v, shared) = view.streams.found(this.0)?;
        view.streams.found(to.get())?.0.at()?;
        if v.at()? > shared.size {
            report(&mut view.guest, [got, put], 0)?;
            return Ok(Step::Done(Answer::new(STG_E_SEEKERROR)));
        }
        let count = u32::clamped(count.0);
        Ok(Step::Ask(Want::Contents(shared.memory), Copying { from: this.0, to: to.get(), count, got, put, stage: Stage::Source }))
    }

    fn resume(mut view: HStreams<'_>, next: Copying, got: Got) -> Result<Step<Want, Copying>, Halt> {
        match next.stage {
            Stage::Source => {
                let (bytes, room) = taken(&mut view, ComObject(next.from), next.count, got.held()?)?;
                let len = room.len;
                let (want, growing) = needs(view.streams, Target { stream: next.to, count: len })?;
                let reset = room.resets_error;
                let stage = match growing {
                    Some(size) => Stage::Growing { bytes, size, reset },
                    None => Stage::Sink { bytes, reset },
                };
                Ok(Step::Ask(want, Copying { stage, ..next }))
            }
            Stage::Growing { bytes, size, reset } => {
                let want = resized(view.streams, next.to, got.handle()?, size)?;
                Ok(Step::Ask(want, Copying { stage: Stage::Sink { bytes, reset }, ..next }))
            }
            Stage::Sink { bytes, reset } => {
                let len = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(Ole32Case::StreamOver4GiB.into()))?;
                let room = claim(view.streams, Target { stream: next.to, count: len }, got.held()?)?;
                fill(&mut view.guest, room, &bytes)?;
                pass(view.streams, ComObject(next.from), len)?;
                report(&mut view.guest, [next.got, next.put], len)?;
                Ok(Step::Done(answered(S_OK, reset || room.resets_error)))
            }
        }
    }
}

/// SetSize の途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Sizing {
    /// 流れ。
    stream: u32,
    /// 新しい大きさ。
    size: u32,
}

/// `IStream::SetSize(this, libNewSize)`。上の 32 ビットは見ない。
///
/// # 契約
/// - 拒む: 流れでない、伸ばせないブロックは `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 大きさを下の語にして S_OK。伸びた所は 0。位置と最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub struct SetSize;

impl Operation for SetSize {
    type Args = (ComObject, LargeInteger);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Sizing;

    fn start(view: HStreams<'_>, (this, size): Self::Args) -> Result<Step<Want, Sizing>, Halt> {
        let (_, shared) = view.streams.found(this.0)?;
        let size = sake_num::low_word(size.0);
        Ok(Step::Ask(grow(shared, size), Sizing { stream: this.0, size }))
    }

    fn resume(view: HStreams<'_>, next: Sizing, got: Got) -> Result<Step<Want, Sizing>, Halt> {
        let (v, shared) = view.streams.found(next.stream)?;
        regrown(view.streams, v.shared, shared, got.handle()?, next.size)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
