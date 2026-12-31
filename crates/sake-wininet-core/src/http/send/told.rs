//! 通信する関数の途中と終わりに、溜めた状態の知らせを呼ぶ。
//!
//! 関数は知らせを [`crate::http::Handles`] に溜め、`Told` の付く関数が止まるたびと終わりに、溜めた順に一つずつ手続きを呼んでから、関数の
//! 頼みか答えを出す。

use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{CloseHandle, ConnectA, ConnectW, NetAsk, OpenRequestA, OpenRequestW, OpenUrlA, OpenUrlW, QueryDataAvailable, ReadFile, SendRequestA, Sending};
use crate::http::status::Notice;

/// 知らせを呼ぶ関数の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// 通信の頼み。
    Net(NetAsk),
    /// 状態の知らせの手続きを呼ぶ。
    Tell(Invoke),
}

impl Ask for Request {
    type Reply = ();
}

/// 知らせを呼び終えた後にすること。
#[derive(Clone, Copy, Debug, Save)]
pub enum After<N> {
    /// 関数の答え。
    Answer(Answer),
    /// 通信の頼みと、関数の続き。
    Ask(NetAsk, N),
}

/// 知らせを呼ぶ関数の続き。
#[derive(Clone, Debug, Save)]
pub enum Telling<N> {
    /// 関数の続き。
    Running(N),
    /// 残りの知らせ (後ろから呼ぶ) と、その後。
    Calling(Vec<Notice>, After<N>),
}

/// 知らせ `rest` (後ろから呼ぶ) の次を呼ぶか、`after` を出す。
fn deliver<N>(word: Word, mut rest: Vec<Notice>, after: After<N>) -> Step<Request, Telling<N>> {
    match rest.pop() {
        Some(notice) => Step::Ask(Request::Tell(notice.call(word)), Telling::Calling(rest, after)),
        None => match after {
            After::Answer(answer) => Step::Done(answer),
            After::Ask(ask, next) => Step::Ask(Request::Net(ask), Telling::Running(next)),
        },
    }
}

/// 関数の進んだ結果 `step` を、溜まった知らせを先に呼ぶ形にする。
fn told<N>(state: &mut Sending<'_>, step: Step<NetAsk, N>) -> Step<Request, Telling<N>> {
    let mut notices = state.wire.handles.take_notices();
    notices.reverse();
    let after = match step {
        Step::Done(answer) => After::Answer(answer),
        Step::Ask(ask, next) => After::Ask(ask, next),
    };
    deliver(state.word, notices, after)
}

/// 関数を、状態の知らせを呼びながら進める関数にする。型の引数を持つ一つの実装にすると Flux が止まるので、関数ごとに作る。
macro_rules! telling {
    ($($(#[$doc:meta])* $name:ident = $inner:ty;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = <$inner as Operation>::Args;
            type State<'a> = Sending<'a>;
            type Ask = Request;
            type Next = Telling<<$inner as Operation>::Next>;

            /// # 契約
            /// - 後: 関数が溜めた知らせを順に呼んでから、関数の頼みか答えを出す @test(notices_are_called_before_the_answer)
            fn start(mut state: Sending<'_>, args: Self::Args) -> Result<Step<Request, Self::Next>, Halt> {
                let step = <$inner as Operation>::start(state.reborrow(), args)?;
                Ok(told(&mut state, step))
            }

            fn resume(mut state: Sending<'_>, next: Self::Next, (): ()) -> Result<Step<Request, Self::Next>, Halt> {
                match next {
                    Telling::Running(next) => {
                        let step = <$inner as Operation>::resume(state.reborrow(), next, ())?;
                        Ok(told(&mut state, step))
                    }
                    Telling::Calling(rest, after) => Ok(deliver(state.word, rest, after)),
                }
            }
        }
    )*};
}

telling! {
    /// `InternetConnectA`。
    ToldConnectA = ConnectA;
    /// `InternetConnectW`。
    ToldConnectW = ConnectW;
    /// `HttpOpenRequestA`。
    ToldOpenRequestA = OpenRequestA;
    /// `HttpOpenRequestW`。
    ToldOpenRequestW = OpenRequestW;
    /// `InternetCloseHandle`。
    ToldCloseHandle = CloseHandle;
    /// `HttpSendRequestA`。
    ToldSendRequestA = SendRequestA;
    /// `InternetOpenUrlA`。
    ToldOpenUrlA = OpenUrlA;
    /// `InternetOpenUrlW`。
    ToldOpenUrlW = OpenUrlW;
    /// `InternetReadFile`。
    ToldReadFile = ReadFile;
    /// `InternetQueryDataAvailable`。
    ToldQueryDataAvailable = QueryDataAvailable;
}
