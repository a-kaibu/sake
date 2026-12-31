//! 流れを作る・写す・手放す (SHCreateMemStream・Clone・Release)。

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::FIRST_CAPACITY;
use super::calls::{S_OK, Streams, contents, store};
use super::streams::{Data, Dropped};
use super::want::{Got, Want};
use crate::cases::ShlwapiCase;
use crate::heap::Heap;

/// SHCreateMemStream の途中。
#[derive(Clone, Debug, Save)]
pub enum Creating {
    /// 中身のブロックを頼んだ。
    Block {
        /// 元の写し。
        bytes: Vec<u8>,
        /// 頼んだ大きさ。
        capacity: u32,
    },
    /// 中身 `id` の流れのオブジェクトを頼んだ。
    Object(u32),
    /// 作った流れ `addr` の後で、読み込みを頼んだ。
    Loading(u32),
}

/// `SHCreateMemStream(pInit, cbInit)`。最後のエラーは、combase がまだ読み込まれていなければ読み込みの初期化の値。
pub struct Create;

impl Operation for Create {
    type Args = (Va, DataLength);
    type State<'a> = Streams<'a>;
    type Ask = Want;
    type Next = Creating;

    fn start(mut view: Streams<'_>, (from, size): (Va, DataLength)) -> Result<Step<Want, Creating>, Halt> {
        let bytes = contents(&mut view.guest, from.get(), if from.get() == 0 { 0 } else { size.0 })?;
        let length = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
        let capacity = length.max(FIRST_CAPACITY);
        Ok(Step::Ask(Want::Heap(Heap::Block(capacity)), Creating::Block { bytes, capacity }))
    }

    fn resume(mut view: Streams<'_>, next: Creating, got: Got) -> Result<Step<Want, Creating>, Halt> {
        match next {
            Creating::Block { bytes, capacity } => {
                let block = got.address()?.ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
                store(&mut view.guest, block, &bytes)?;
                let length = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
                let id = view.streams.add_content(Data::unshared(block, capacity, length));
                Ok(Step::Ask(Want::Open, Creating::Object(id)))
            }
            Creating::Object(id) => {
                let addr = got.address()?.ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
                view.streams.open(addr, id, 0)?;
                Ok(Step::Ask(Want::LoadStreams, Creating::Loading(addr)))
            }
            Creating::Loading(addr) => Ok(Step::Done(match got.loaded()? {
                Some(error) => Answer::fail(error, addr),
                None => Answer::new(addr),
            })),
        }
    }
}

/// Clone の途中: 中身と位置と出力先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Cloning {
    /// 中身の番号。
    id: u32,
    /// 位置。
    position: u32,
    /// 出力先。
    out: WordOut,
}

/// `IStream::Clone(this, ppstm)`。同じ中身を分け合い、同じ位置の流れを作る。
pub struct Twin;

impl Operation for Twin {
    type Args = (ComObject, WordOut);
    type State<'a> = Streams<'a>;
    type Ask = Want;
    type Next = Cloning;

    fn start(view: Streams<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Want, Cloning>, Halt> {
        let now = view.streams.now(this.0)?;
        if out.at().get() == 0 {
            return Err(Halt::Refused(ShlwapiCase::NullStreamOut.into()));
        }
        Ok(Step::Ask(Want::Open, Cloning { id: now.id, position: now.position, out }))
    }

    fn resume(mut view: Streams<'_>, next: Cloning, got: Got) -> Result<Step<Want, Cloning>, Halt> {
        let addr = got.address()?.ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
        view.streams.open(addr, next.id, next.position)?;
        view.guest.write(next.out.at(), &next.out.encoded(addr))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// Release の途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Releasing {
    /// 中身のブロックを返した後、区画を空ける。
    Object(u32),
    /// 区画を空けた。
    Closed,
}

/// `IStream::Release(this)`。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Streams<'a>;
    type Ask = Want;
    type Next = Releasing;

    fn start(view: Streams<'_>, (this,): (ComObject,)) -> Result<Step<Want, Releasing>, Halt> {
        Ok(match view.streams.release(this.0)? {
            Dropped::Kept(left) => Step::Done(Answer::new(left)),
            Dropped::Stream => Step::Ask(Want::Close(this.0), Releasing::Closed),
            Dropped::Content(block) => Step::Ask(Want::Heap(Heap::Return(block)), Releasing::Object(this.0)),
        })
    }

    fn resume(_: Streams<'_>, next: Releasing, got: Got) -> Result<Step<Want, Releasing>, Halt> {
        got.address()?;
        Ok(match next {
            Releasing::Object(this) => Step::Ask(Want::Close(this), Releasing::Closed),
            Releasing::Closed => Step::Done(Answer::new(0)),
        })
    }
}
