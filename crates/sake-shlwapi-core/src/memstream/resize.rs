//! 中身の長さを変える IStream の方法 (SetSize・Write・CopyTo)。ブロックが足りなければ取り直してから、伸びた所を 0 で埋める。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::portable::{LargeInteger, PortableArgs};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calls::{S_OK, Streams, contents, store, take_bytes};
use super::streams::Now;
use super::want::{Got, Want};
use super::{Asked, Cursor, Grown, grown};
use crate::cases::ShlwapiCase;
use crate::heap::Heap;

/// 長さを変えた後にすること。
#[derive(Clone, Debug, Save)]
pub enum After {
    /// SetSize: 何もしない。
    Sized,
    /// 流れ `to` の今の位置に `bytes` を書き、位置をその終わりにする。
    Append {
        /// 書く流れ。
        to: u32,
        /// 書くバイト。
        bytes: Vec<u8>,
        /// 書いた後に数を書く所。
        report: Report,
    },
}

/// 書いた数の知らせ先。
#[derive(Clone, Copy, Debug, Save)]
pub enum Report {
    /// Write: 32 ビットの数。
    Written(Va),
    /// CopyTo: 読んだ数と書いた数を、64 ビットで。
    Copied {
        /// 読んだ数の出力先。
        read: Va,
        /// 書いた数の出力先。
        written: Va,
    },
}

/// ヒープの返事を待つ段。
#[derive(Clone, Copy, Debug, Save)]
enum Stage {
    /// 望む容量のブロックを頼んだ。
    Wished(u32),
    /// 長さちょうどのブロックを頼んだ。
    Exact,
    /// 中身を移した後、古いブロックを返すよう頼んだ。
    Returning {
        /// 新しいブロック。
        block: u32,
        /// その大きさ。
        capacity: u32,
    },
}

/// 長さを変える途中。
#[derive(Clone, Debug, Save)]
pub struct Growing {
    /// 中身の番号。
    id: u32,
    /// 新しい長さ。
    length: u32,
    /// 待つ段。
    stage: Stage,
    /// 後にすること。
    after: After,
}

/// 中身 `id` の長さを `length` にしてから `after` をする。
fn resize(view: &mut Streams<'_>, id: u32, length: u32, after: After) -> Result<Step<Want, Growing>, Halt> {
    let data = view.streams.content(id)?;
    match grown(Grown { capacity: data.capacity, length }) {
        Some(wished) => Ok(Step::Ask(Want::Heap(Heap::Block(wished)), Growing { id, length, stage: Stage::Wished(wished), after })),
        None => finish(view, id, length, after),
    }
}

/// 新しいブロックが取れたので、中身を移して古いブロックを返す。
fn move_to(view: &mut Streams<'_>, growing: Growing, block: u32, capacity: u32) -> Result<Step<Want, Growing>, Halt> {
    let data = view.streams.content(growing.id)?;
    let bytes = contents(&mut view.guest, data.block, data.length)?;
    store(&mut view.guest, block, &bytes)?;
    Ok(Step::Ask(Want::Heap(Heap::Return(data.block)), Growing { stage: Stage::Returning { block, capacity }, ..growing }))
}

/// 容量が足りるブロックになった中身の伸びた所を 0 で埋め、長さを変えて `after` をする。
fn finish(view: &mut Streams<'_>, id: u32, length: u32, after: After) -> Result<Step<Want, Growing>, Halt> {
    let mut data = view.streams.content(id)?;
    let end = Cursor { position: data.length, length };
    let gap = end.readable(u32::MAX);
    if gap != 0 {
        store(&mut view.guest, end.place(data.block), &vec![0; sake_num::host_len(gap)])?;
    }
    data.length = length;
    view.streams.put_content(id, data);
    match after {
        After::Sized => Ok(Step::Done(Answer::new(S_OK))),
        After::Append { to, bytes, report } => write_at(view, to, &bytes, report),
    }
}

/// 流れへの書き込みの前後。
struct Plan {
    /// 書く前の流れ。
    now: Now,
    /// 書くバイトの数。
    count: u32,
    /// 書いた後の位置と長さ。
    after: Cursor,
}

/// 流れ `to` に `bytes` を書くと、位置と長さがどうなるか。
fn plan(view: &Streams<'_>, to: u32, bytes: &[u8]) -> Result<Plan, Halt> {
    let now = view.streams.now(to)?;
    let count = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
    let after = now.cursor().written(count).ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
    Ok(Plan { now, count, after })
}

/// 長さの足りた流れ `to` の今の位置に `bytes` を書き、知らせる。
fn write_at(view: &mut Streams<'_>, to: u32, bytes: &[u8], report: Report) -> Result<Step<Want, Growing>, Halt> {
    let Plan { now, count, after } = plan(view, to, bytes)?;
    if count != 0 {
        store(&mut view.guest, now.place(), bytes)?;
    }
    view.streams.seek_to(to, after.position)?;
    match report {
        Report::Written(done) => view.guest.write_optional_words(done, &[count])?,
        Report::Copied { read, written } => {
            view.guest.write_optional_words(read, &[count, 0])?;
            view.guest.write_optional_words(written, &[count, 0])?;
        }
    }
    Ok(Step::Done(Answer::new(S_OK)))
}

/// 流れ `to` の今の位置に `bytes` を書く。長さが伸びるなら先に伸ばす。
fn append(view: &mut Streams<'_>, to: u32, bytes: Vec<u8>, report: Report) -> Result<Step<Want, Growing>, Halt> {
    let Plan { now, after, .. } = plan(view, to, &bytes)?;
    if after.length == now.data.length { write_at(view, to, &bytes, report) } else { resize(view, now.id, after.length, After::Append { to, bytes, report }) }
}

/// 他の DLL が持つバイト `bytes` を、流れ `this` の今の位置に書く。長さが伸びるなら先に伸ばす。
///
/// # 契約
/// - 後: [`Write`] と同じで、書いた数は知らせない @proptest(sake_shlwapi_core::memstream::tests::any_steps_match_the_model)
///
/// # Errors
///
/// 流れが無いか、ゲストのメモリに触れられなければ止まる訳。
pub fn put(mut view: Streams<'_>, this: ComObject, bytes: Vec<u8>) -> Result<Step<Want, Growing>, Halt> {
    append(&mut view, this.0, bytes, Report::Written(Va::new(0)))
}

/// 長さを変えうる方法の一つ。
pub trait Resizing {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(view: Streams<'_>, args: Self::Args) -> Result<Step<Want, Growing>, Halt>;
}

/// 方法 `R` の呼び出し。
pub struct Resized<R>(PhantomData<R>);

impl<R: Resizing> Operation for Resized<R> {
    type Args = R::Args;
    type State<'a> = Streams<'a>;
    type Ask = Want;
    type Next = Growing;

    fn start(view: Streams<'_>, args: R::Args) -> Result<Step<Want, Growing>, Halt> {
        R::begin(view, args)
    }

    fn resume(mut view: Streams<'_>, growing: Growing, got: Got) -> Result<Step<Want, Growing>, Halt> {
        let address = got.address()?;
        match growing.stage {
            Stage::Wished(wished) => {
                if let Some(block) = address {
                    move_to(&mut view, growing, block, wished)
                } else {
                    let exact = Want::Heap(Heap::Block(growing.length));
                    Ok(Step::Ask(exact, Growing { stage: Stage::Exact, ..growing }))
                }
            }
            Stage::Exact => {
                let block = address.ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
                let length = growing.length;
                move_to(&mut view, growing, block, length)
            }
            Stage::Returning { block, capacity } => {
                let mut data = view.streams.content(growing.id)?;
                (data.block, data.capacity) = (block, capacity);
                view.streams.put_content(growing.id, data);
                finish(&mut view, growing.id, growing.length, growing.after)
            }
        }
    }
}

/// `IStream::SetSize(this, libNewSize)`。上の 32 ビットは見ず、位置は変えない。
pub struct SetSize;

impl Resizing for SetSize {
    type Args = (ComObject, LargeInteger);

    fn begin(mut view: Streams<'_>, (this, size): Self::Args) -> Result<Step<Want, Growing>, Halt> {
        let now = view.streams.now(this.0)?;
        resize(&mut view, now.id, sake_num::low_word(size.0), After::Sized)
    }
}

/// `IStream::Write(this, pv, cb, pcbWritten)`。
pub struct Write;

impl Resizing for Write {
    type Args = (ComObject, Va, DataLength, Va);

    fn begin(mut view: Streams<'_>, (this, buffer, count, done): Self::Args) -> Result<Step<Want, Growing>, Halt> {
        let bytes = contents(&mut view.guest, buffer.get(), count.0)?;
        append(&mut view, this.0, bytes, Report::Written(done))
    }
}

/// `IStream::CopyTo(this, pstm, cb, pcbRead, pcbWritten)`。行き先はこの DLL の別の流れに限る。
pub struct CopyTo;

impl Resizing for CopyTo {
    type Args = (ComObject, Va, LargeInteger, Va, Va);

    fn begin(mut view: Streams<'_>, (this, target, asked, read, written): Self::Args) -> Result<Step<Want, Growing>, Halt> {
        let now = view.streams.now(this.0)?;
        if target.get() == this.0 || !view.streams.holds(target.get()) {
            return Err(Halt::Refused(ShlwapiCase::OtherCopyTarget.into()));
        }
        let [count, above] = [sake_num::low_word(asked.0), sake_num::low_word(asked.0 >> 32)];
        let count = now.cursor().copyable(Asked { count, above }).ok_or(Halt::Refused(ShlwapiCase::CopyBeyondStream.into()))?;
        let bytes = take_bytes(&mut view, this.0, count)?;
        append(&mut view, target.get(), bytes, Report::Copied { read, written })
    }
}
