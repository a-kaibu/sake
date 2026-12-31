//! 画素の形式の関数 (`ChoosePixelFormat` など)。
//!
//! Windows の gdi32 と同じく、opengl32 を (載っていなければ呼び出しの間だけ) 読み込んで、同じ名前の入口に引数のまま任せる
//! (guest/pixfmt.golden)。gdi32 の状態には触れない。

#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use sake_winapi::args::{DataLength, Hdc, Index};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

/// opengl32 の入口の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward {
    /// 入口の名前。
    pub entry: &'static str,
    /// 引数の語。
    pub words: Vec<u32>,
}

/// 答えは入口の返した値。最後のエラーは入口が書いたまま。
impl Ask for Forward {
    type Reply = u32;
}

/// 一つの行の、任せる入口と引数の語。
pub trait Row {
    /// 引数の組。
    type Args: PortableArgs;
    /// 入口の名前。
    const ENTRY: &'static str;

    /// 引数の順の語。
    fn words(args: Self::Args) -> Vec<u32>;
}

/// 行 `R` の関数。
#[derive(Debug)]
pub struct Forwarding<R>(PhantomData<R>);

impl<R: Row> Operation for Forwarding<R> {
    type Args = R::Args;
    type State<'a> = ();
    type Ask = Forward;
    type Next = u32;

    fn start((): (), args: R::Args) -> Result<Step<Forward, u32>, Halt> {
        Ok(Step::Ask(Forward { entry: R::ENTRY, words: R::words(args) }, 0))
    }

    fn resume((): (), _: u32, value: u32) -> Result<Step<Forward, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}

/// `ChoosePixelFormat`。
#[derive(Debug)]
pub struct Choosing;
/// `DescribePixelFormat`。
#[derive(Debug)]
pub struct Describing;
/// `GetPixelFormat`。
#[derive(Debug)]
pub struct Getting;
/// `SetPixelFormat`。
#[derive(Debug)]
pub struct Setting;
/// `SwapBuffers`。
#[derive(Debug)]
pub struct Swapping;

impl Row for Choosing {
    type Args = (Hdc, Va);
    const ENTRY: &'static str = "ChoosePixelFormat";

    fn words((dc, wanted): Self::Args) -> Vec<u32> {
        vec![dc.0, wanted.get()]
    }
}

impl Row for Describing {
    type Args = (Hdc, Index, DataLength, Va);
    const ENTRY: &'static str = "DescribePixelFormat";

    fn words((dc, index, size, out): Self::Args) -> Vec<u32> {
        vec![dc.0, index.0, size.0, out.get()]
    }
}

impl Row for Getting {
    type Args = (Hdc,);
    const ENTRY: &'static str = "GetPixelFormat";

    fn words((dc,): Self::Args) -> Vec<u32> {
        vec![dc.0]
    }
}

impl Row for Setting {
    type Args = (Hdc, Index, Va);
    const ENTRY: &'static str = "SetPixelFormat";

    fn words((dc, index, wanted): Self::Args) -> Vec<u32> {
        vec![dc.0, index.0, wanted.get()]
    }
}

impl Row for Swapping {
    type Args = (Hdc,);
    const ENTRY: &'static str = "SwapBuffers";

    fn words((dc,): Self::Args) -> Vec<u32> {
        vec![dc.0]
    }
}

/// `ChoosePixelFormat`。
pub type ChoosePixelFormat = Forwarding<Choosing>;
/// `DescribePixelFormat`。
pub type DescribePixelFormat = Forwarding<Describing>;
/// `GetPixelFormat`。
pub type GetPixelFormat = Forwarding<Getting>;
/// `SetPixelFormat`。
pub type SetPixelFormat = Forwarding<Setting>;
/// `SwapBuffers`。
pub type SwapBuffers = Forwarding<Swapping>;
