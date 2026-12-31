//! 流れを作る・写す・手放す (CreateStreamOnHGlobal・Clone・Release)。

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, Hglobal};
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::E_INVALIDARG;
use super::calls::HStreams;
use super::table::{Dropped, Shared, Twins};
use super::want::{Got, Want};
use crate::cases::Ole32Case;
use crate::guid::calls::S_OK;

/// CreateStreamOnHGlobal の途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Creating {
    /// 空のブロックを頼んだ。
    Empty {
        /// fDeleteOnRelease。
        delete: bool,
        /// 出力先。
        out: WordOut,
    },
    /// ブロックの大きさを頼んだ。
    Sizing {
        /// ブロックの手。
        memory: u32,
        /// fDeleteOnRelease。
        delete: bool,
        /// 出力先。
        out: WordOut,
    },
    /// オブジェクトを頼んだ。
    Object {
        /// 中身。
        content: Shared,
        /// 出力先。
        out: WordOut,
    },
}

/// `CreateStreamOnHGlobal(hGlobal, fDeleteOnRelease, ppstm)`。
///
/// # 契約
/// - 拒む: Global のブロックでない手、書けない出力先は `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 出力先が NULL なら E_INVALIDARG。他は参照 1 の流れを作って出力先へ書き、最後のエラーを 0 にして S_OK。HGLOBAL が NULL なら、空の動かせるブロックを作る @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olestream::the_default_host_matches_windows)
pub struct Create;

impl Operation for Create {
    type Args = (Hglobal, Bool32, WordOut);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Creating;

    fn start(_: HStreams<'_>, (memory, delete, out): Self::Args) -> Result<Step<Want, Creating>, Halt> {
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let delete = delete.0 != 0;
        Ok(match memory.0 {
            0 => Step::Ask(Want::Empty, Creating::Empty { delete, out }),
            memory => Step::Ask(Want::Contents(memory), Creating::Sizing { memory, delete, out }),
        })
    }

    fn resume(mut view: HStreams<'_>, next: Creating, got: Got) -> Result<Step<Want, Creating>, Halt> {
        Ok(match next {
            Creating::Empty { delete, out } => {
                let memory = got.handle()?;
                Step::Ask(Want::Contents(memory), Creating::Sizing { memory, delete, out })
            }
            Creating::Sizing { memory, delete, out } => Step::Ask(Want::Open, Creating::Object { content: Shared { memory, delete, size: got.held()?.size }, out }),
            Creating::Object { content, out } => {
                let stream = got.handle()?;
                view.streams.open(stream, content)?;
                refuse_fault(view.guest.write(out.at(), &out.encoded(stream)), Ole32Case::UnwritableOut)?;
                Step::Done(Answer::fail(WinError::SUCCESS, S_OK))
            }
        })
    }
}

/// Clone の途中: 写す流れと出力先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Cloning {
    /// 写す流れ。
    stream: u32,
    /// 出力先。
    out: WordOut,
}

/// `IStream::Clone(this, ppstm)`。中身を分け合い、同じ位置から始まる流れを作る。
///
/// # 契約
/// - 拒む: 流れでない、書けない出力先は `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 出力先が NULL なら E_INVALIDARG。他は参照 1 の流れを書いて S_OK。最後のエラーは変えない @test(sake::guests olestream::the_default_host_matches_windows)
pub struct Twin;

impl Operation for Twin {
    type Args = (ComObject, WordOut);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Cloning;

    fn start(view: HStreams<'_>, (this, out): Self::Args) -> Result<Step<Want, Cloning>, Halt> {
        view.streams.found(this.0)?;
        Ok(if out.at().get() == 0 { Step::Done(Answer::new(E_INVALIDARG)) } else { Step::Ask(Want::Open, Cloning { stream: this.0, out }) })
    }

    fn resume(mut view: HStreams<'_>, next: Cloning, got: Got) -> Result<Step<Want, Cloning>, Halt> {
        let twin = got.handle()?;
        view.streams.split(Twins { from: next.stream, twin })?;
        refuse_fault(view.guest.write(next.out.at(), &next.out.encoded(twin)), Ole32Case::UnwritableOut)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// Release の途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Releasing {
    /// 中身が消えた後で、区画を空けるよう頼んだ。
    Closed(Option<Shared>),
    /// fDeleteOnRelease のブロックの解放を頼んだ。
    Freed,
}

/// `IStream::Release(this)`。
///
/// # 契約
/// - 拒む: 流れでなければ `Halt` @test(sake::guests olestream::the_default_host_matches_windows)
/// - 後: 残りの参照の数を返す。分け合う流れが無くなれば、fDeleteOnRelease のブロックを解放して最後のエラーを 0 にする @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olestream::the_default_host_matches_windows)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = HStreams<'a>;
    type Ask = Want;
    type Next = Releasing;

    fn start(view: HStreams<'_>, (this,): Self::Args) -> Result<Step<Want, Releasing>, Halt> {
        Ok(match view.streams.release(this.0)? {
            Dropped::Kept(left) => Step::Done(Answer::new(left)),
            Dropped::Stream => Step::Ask(Want::Close(this.0), Releasing::Closed(None)),
            Dropped::Content(content) => Step::Ask(Want::Close(this.0), Releasing::Closed(Some(content))),
        })
    }

    fn resume(_: HStreams<'_>, next: Releasing, got: Got) -> Result<Step<Want, Releasing>, Halt> {
        got.done()?;
        Ok(match next {
            Releasing::Closed(None) => Step::Done(Answer::new(0)),
            Releasing::Closed(Some(content)) if content.delete => Step::Ask(Want::Free(content.memory), Releasing::Freed),
            Releasing::Closed(Some(_)) | Releasing::Freed => Step::Done(Answer::fail(WinError::SUCCESS, 0)),
        })
    }
}
