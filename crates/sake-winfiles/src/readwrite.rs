//! ファイルの読み書きの関数 (kernel32 の ReadFile・WriteFile・`_lread`・`_hread`・`_lwrite`・`_hwrite`)。
//!
//! どの要求を出すかをここで決める。出した要求の後は読み書きの終端の仕組みが答えるので、処理は続きを持たない。

#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Handle, Hfile};
use sake_winapi::guest::Va;
use sake_winapi::portable::OverlappedAt;
use sake_winapi::step::{Ask, Halt, Operation, Step};

use sake_kernel32_core::handles::Object;

use crate::transferring::Asked;
use crate::truncating::{Answering, Truncate, Truncating, truncate};

/// ReadFile と WriteFile の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// ハンドル、バッファ、長さ。
    pub asked: Asked,
    /// 転送量の書き先 (NULL なら書かない)。
    pub count: Va,
    /// OVERLAPPED の番地 (NULL なら同期)。
    pub overlapped: Va,
    /// バッファへ読むか。
    pub reading: bool,
}

/// 読み書きの関数が出す要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moving {
    /// 長さ 0 の `_lwrite`: ファイルの長さを今の位置にする。
    Truncate(Truncate),
    /// 転送量を返り値にする同期の読み書き (`_lread` など)。
    Returned {
        /// ハンドル、バッファ、長さ。
        asked: Asked,
        /// バッファへ読むか。
        reading: bool,
    },
    /// OVERLAPPED を渡した読み書き (ファイルなど)。
    Overlapped(Request),
    /// 転送量を番地へ書く読み書き (パイプと NUL は OVERLAPPED があってもここ)。
    Counted(Request),
}

impl Ask for Moving {
    type Reply = core::convert::Infallible;
}

/// 読み書きの始まり。
type Started = Result<Step<Moving, ()>, Halt>;

/// ReadFile (`reading`) と WriteFile。OVERLAPPED を渡さない読み書きと、パイプと NUL は、要求を出す前に呼び出し元の
/// スレッドの中で転送量を 0 にする。
fn counted(state: &mut dyn Truncating, request: Request) -> Started {
    let object = state.object(request.asked.handle);
    if request.overlapped.get() != 0 && !matches!(object, Some(Object::Pipe(_) | Object::Null)) {
        return Ok(Step::Ask(Moving::Overlapped(request), ()));
    }
    if request.count.get() != 0 {
        state.guest().write(request.count, &0_u32.to_le_bytes())?;
    }
    Ok(Step::Ask(Moving::Counted(request), ()))
}

/// ReadFile と WriteFile の引数の並び。
type Arguments = (Handle, Va, DataLength, Va, OverlappedAt);

/// 引数の並びを [`Request`] にする。
const fn request((handle, buffer, len, count, overlapped): Arguments, reading: bool) -> Request {
    Request { asked: Asked { handle, buffer, len: len.0 }, count, overlapped: overlapped.at(), reading }
}

/// ReadFile。
#[derive(Clone, Copy, Debug)]
pub struct ReadFile;

impl Operation for ReadFile {
    type State<'a> = &'a mut dyn Truncating;
    type Args = Arguments;
    type Ask = Moving;
    type Next = ();

    fn start(state: Self::State<'_>, args: Self::Args) -> Started {
        counted(state, request(args, true))
    }

    fn resume(_: Self::State<'_>, (): (), reply: core::convert::Infallible) -> Started {
        match reply {}
    }
}

/// WriteFile。
#[derive(Clone, Copy, Debug)]
pub struct WriteFile;

impl Operation for WriteFile {
    type State<'a> = &'a mut dyn Truncating;
    type Args = Arguments;
    type Ask = Moving;
    type Next = ();

    fn start(state: Self::State<'_>, args: Self::Args) -> Started {
        counted(state, request(args, false))
    }

    fn resume(_: Self::State<'_>, (): (), reply: core::convert::Infallible) -> Started {
        match reply {}
    }
}

/// `_lread` と `_hread`: 今の位置から読み、読んだ数を返す。
#[derive(Clone, Copy, Debug)]
pub struct Lread;

impl Operation for Lread {
    type State<'a> = &'a mut dyn Truncating;
    type Args = (Hfile, Va, DataLength);
    type Ask = Moving;
    type Next = ();

    fn start(_: Self::State<'_>, (file, buffer, bytes): Self::Args) -> Started {
        let asked = Asked { handle: Handle(file.0), buffer, len: bytes.0 };
        Ok(Step::Ask(Moving::Returned { asked, reading: true }, ()))
    }

    fn resume(_: Self::State<'_>, (): (), reply: core::convert::Infallible) -> Started {
        match reply {}
    }
}

/// `_lwrite` と `_hwrite`: 今の位置へ書き、書いた数を返す。長さ 0 はファイルの長さを今の位置にして 0。
#[derive(Clone, Copy, Debug)]
pub struct Lwrite;

impl Operation for Lwrite {
    type State<'a> = &'a mut dyn Truncating;
    type Args = (Hfile, Va, DataLength);
    type Ask = Moving;
    type Next = ();

    fn start(state: Self::State<'_>, (file, buffer, bytes): Self::Args) -> Started {
        let handle = Handle(file.0);
        if bytes.0 != 0 {
            let asked = Asked { handle, buffer, len: bytes.0 };
            return Ok(Step::Ask(Moving::Returned { asked, reading: false }, ()));
        }
        Ok(match truncate(state, handle, Answering::Returned)? {
            Step::Done(answer) => Step::Done(answer),
            Step::Ask(asked, ()) => Step::Ask(Moving::Truncate(asked), ()),
        })
    }

    fn resume(_: Self::State<'_>, (): (), reply: core::convert::Infallible) -> Started {
        match reply {}
    }
}
