//! ole32 の関数の頼み: 最後のエラーを置くことと、ゲストのオブジェクトの関数を呼ぶこと。

use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Ask, KeepError};

/// ole32 の関数の、どの DLL の行からも運べる頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// 最後のエラーを置く。
    Error(KeepError),
    /// オブジェクトの関数を呼ぶ。
    Call(Invoke),
}

/// [`Request`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// 最後のエラーを置いた。
    Kept,
    /// オブジェクトの関数が戻った。
    Returned(Returned),
}

impl Ask for Request {
    type Reply = Told;
}
