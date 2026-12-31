//! 中身に触れる方法 (Read・Write・CopyTo・SetSize)。

use sake_num::Clamped as _;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::STG_E_SEEKERROR;
use super::calls::HStreams;
use super::table::{Shared, Streams};
use super::want::{Got, Held, Want};
use crate::cases::Ole32Case;
use crate::flow::Spot;
use crate::guid::calls::S_OK;
use crate::place::{Block, Place, block_bytes};

/// ゲストのメモリの中の、流れの中身の `len` バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// ブロックの中の場所。
    pub at: u32,
    /// バイト数。
    pub len: u32,
    /// 触れた後の GlobalUnlock が最後のエラーを 0 にするか。
    pub resets_error: bool,
}

/// 流れの中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 流れの大きさ。
    pub size: u32,
    /// 始まり。
    pub from: u32,
    /// バイト数。
    pub len: u32,
}

/// ブロック `held` の中の、流れの範囲 `stretch` の場所。
///
/// # Errors
///
/// ゲストが HGLOBAL を流れの大きさより小さくしていれば拒む (Windows はブロックの外を読み書きする)。
///
/// # 契約
/// - 後: ブロックの中の場所。0 バイトなら触れないので最後のエラーは変わらない @test(a_room_is_inside_the_block)
pub fn room_of(held: Held, Stretch { size, from, len }: Stretch) -> Result<Room, Halt> {
    let at = Place { at: from, size }.inside(Block { start: held.start, size: held.size }).ok_or(Halt::Refused(Ole32Case::StreamBlockShrunk.into()))?;
    Ok(Room { at, len, resets_error: len != 0 && held.resets_error })
}

/// 流れ `stream` の位置を `len` だけ進める。
///
/// # Errors
///
/// 流れでない、位置が 2^32 以上になるなら拒む (Windows で測っていない)。
///
/// # 契約
/// - 後: 位置が `len` だけ進む @test(a_pass_moves_forward)
pub fn pass(streams: &mut Streams, ComObject(stream): ComObject, len: u32) -> Result<(), Halt> {
    let (view, shared) = streams.found(stream)?;
    let at = Place { at: view.at()?, size: shared.size }.after(len).ok_or(Halt::Refused(Ole32Case::StreamOver4GiB.into()))?;
    streams.move_to(stream, Spot::At(at))
}

/// 答え `value` に、触れた GlobalUnlock の最後のエラーを足す。
const fn answered(value: u32, resets_error: bool) -> Answer {
    if resets_error { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) }
}

/// `room` のバイト。
///
/// # Errors
///
/// 流れのブロックが読めなければ内部の不変条件の違反。
///
/// # 契約
/// - 後: 場所のバイト @test(sake::guests olestream::the_default_host_matches_windows)
pub fn peek(guest: &mut Guest<'_>, room: Room) -> Result<Vec<u8>, Halt> {
    if room.len == 0 {
        return Ok(Vec::new());
    }
    refuse_fault(guest.read_vec(Va::new(room.at), sake_num::host_len(room.len)), Ole32Case::UnreadableBytes)
}

/// 空けた場所 `room` へ `bytes` を書く。
///
/// # Errors
///
/// 書けなければ扱わない使い方。
///
/// # 契約
/// - 前: `bytes` の長さは `room` のバイト数 @caller
/// - 後: 場所に `bytes` がある @test(sake::guests olestream::the_default_host_matches_windows)
pub fn fill(guest: &mut Guest<'_>, room: Room, bytes: &[u8]) -> Result<(), Halt> {
    if room.len == 0 {
        return Ok(());
    }
    refuse_fault(guest.write(Va::new(room.at), bytes), Ole32Case::UnwritableOut)
}

/// 中身 `shared` の `number` の大きさを `end` にする頼み。
const fn grow(shared: Shared, end: u32) -> Want {
    Want::Resize { memory: shared.memory, bytes: block_bytes(end) }
}

/// 伸縮した後の手と大きさを覚える。
fn regrown(streams: &mut Streams, number: u32, shared: Shared, memory: u32, size: u32) -> Result<Shared, Halt> {
    let shared = Shared { memory, size, ..shared };
    streams.replace(number, shared)?;
    Ok(shared)
}

/// 流れ `stream` の位置から `count` バイトまでの中身。位置は進めない。
fn taken(view: &mut HStreams<'_>, ComObject(stream): ComObject, count: u32, held: Held) -> Result<(Vec<u8>, Room), Halt> {
    let (v, shared) = view.streams.found(stream)?;
    let from = v.at()?;
    let len = Place { at: from, size: shared.size }.readable(count);
    let room = room_of(held, Stretch { size: shared.size, from, len })?;
    Ok((peek(&mut view.guest, room)?, room))
}

/// Read の途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 流れ。
    stream: u32,
    /// 頼んだバイト数。
    count: u32,
    /// 写す先。
    into: Va,
    /// 読んだ数の出力先。
    done: Va,
}

/// `IStream::Read(this, pv, cb, pcbRead)`。
///
/// # 契約
/// - 拒む: 流れでない、書けない出力先は `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 位置から終わりまでの `count` バイトまでを写して S_OK。読んだ数を (出力先が NULL でなければ) 書く。終わりから先なら 0 バイト @test(sake::guests olestream::the_default_host_matches_windows)
pub struct Read;

impl Operation for Read {
    type Args = (ComObject, Va, DataLength, Va);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Reading;

    fn start(view: HStreams<'_>, (this, into, count, done): Self::Args) -> Result<Step<Want, Reading>, Halt> {
        let (v, shared) = view.streams.found(this.0)?;
        v.at()?;
        Ok(Step::Ask(Want::Contents(shared.memory), Reading { stream: this.0, count: count.0, into, done }))
    }

    fn resume(mut view: HStreams<'_>, next: Reading, got: Got) -> Result<Step<Want, Reading>, Halt> {
        let (bytes, room) = taken(&mut view, ComObject(next.stream), next.count, got.held()?)?;
        let len = room.len;
        pass(view.streams, ComObject(next.stream), len)?;
        if !bytes.is_empty() {
            refuse_fault(view.guest.write(next.into, &bytes), Ole32Case::UnwritableOut)?;
        }
        refuse_fault(view.guest.write_optional_words(next.done, &[len]), Ole32Case::UnwritableOut)?;
        Ok(Step::Done(answered(S_OK, room.resets_error)))
    }
}

/// 中身を伸ばしてから書く先。
#[derive(Clone, Copy, Debug, Save)]
struct Target {
    /// 書く流れ。
    stream: u32,
    /// 書くバイト数。
    count: u32,
}

/// 流れ `target` を書けるように伸ばす頼みか、中身の場所の頼み。
///
/// 返すのは、次の頼みと、伸ばした後に覚え直す大きさ (伸ばさないなら `None`)。
fn needs(streams: &Streams, Target { stream, count }: Target) -> Result<(Want, Option<u32>), Halt> {
    let (view, shared) = streams.found(stream)?;
    let end = Place { at: view.at()?, size: shared.size }.after(count).ok_or(Halt::Refused(Ole32Case::StreamOver4GiB.into()))?;
    Ok(if end > shared.size { (grow(shared, end), Some(end)) } else { (Want::Contents(shared.memory), None) })
}

/// 伸ばした手を覚えて、中身の場所を頼む。
fn resized(streams: &mut Streams, stream: u32, memory: u32, size: u32) -> Result<Want, Halt> {
    let (view, shared) = streams.found(stream)?;
    regrown(streams, view.shared, shared, memory, size)?;
    Ok(Want::Contents(memory))
}

/// 中身の場所 `held` に、流れ `target` の位置から書く場所を空けて位置を進める。
fn claim(streams: &mut Streams, Target { stream, count }: Target, held: Held) -> Result<Room, Halt> {
    let (view, shared) = streams.found(stream)?;
    let from = view.at()?;
    let room = room_of(held, Stretch { size: shared.size, from, len: count })?;
    pass(streams, ComObject(stream), count)?;
    Ok(room)
}

/// Write の途中。
#[derive(Clone, Copy, Debug, Save)]
pub struct Writing {
    /// 書く先。
    target: Target,
    /// 読む番地。
    from: Va,
    /// 書いた数の出力先。
    done: Va,
    /// ブロックを伸ばしている間の新しい大きさ。
    growing: Option<u32>,
}

/// `IStream::Write(this, pv, cb, pcbWritten)`。
///
/// # 契約
/// - 拒む: 流れでない、読めない入れ物、書けない出力先、伸ばせないブロックは `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 位置へ `count` バイトを書いて S_OK。終わりを越えれば伸ばす。書いた数を (出力先が NULL でなければ) 書く @test(sake::guests olestream::the_default_host_matches_windows)
pub struct Write;

impl Operation for Write {
    type Args = (ComObject, Va, DataLength, Va);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Writing;

    fn start(view: HStreams<'_>, (this, from, count, done): Self::Args) -> Result<Step<Want, Writing>, Halt> {
        let target = Target { stream: this.0, count: count.0 };
        let (want, growing) = needs(view.streams, target)?;
        Ok(Step::Ask(want, Writing { target, from, done, growing }))
    }

    fn resume(mut view: HStreams<'_>, next: Writing, got: Got) -> Result<Step<Want, Writing>, Halt> {
        if let Some(size) = next.growing {
            let want = resized(view.streams, next.target.stream, got.handle()?, size)?;
            return Ok(Step::Ask(want, Writing { growing: None, ..next }));
        }
        let room = claim(view.streams, next.target, got.held()?)?;
        let bytes = if next.target.count == 0 {
            Vec::new()
        } else {
            refuse_fault(view.guest.read_vec(next.from, sake_num::host_len(next.target.count)), Ole32Case::UnreadableBytes)?
        };
        fill(&mut view.guest, room, &bytes)?;
        refuse_fault(view.guest.write_optional_words(next.done, &[next.target.count]), Ole32Case::UnwritableOut)?;
        Ok(Step::Done(answered(S_OK, room.resets_error)))
    }
}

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
