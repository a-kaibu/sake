//! AppKit の頁がほかのライブラリから使う番地。

use crate::objc::library::Root;

/// ほかのライブラリから使う番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imports {
    /// `NSObject` のクラス。
    pub object: Root,
    /// `objc_msgSend`。
    pub send: Send,
    /// C の `exit`。
    pub exit: Exit,
    /// 定数の文字列のクラス (Foundation)。実行ループのモードの名前に使う。
    pub constant: Constant,
    /// `NSBundle` のクラス (Foundation)。nib を読むメソッドを足す。
    pub bundle: Bundle,
}

/// 定数の文字列のクラスの番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Constant(pub u64);

/// `objc_msgSend` の番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Send(pub u64);

/// C の `exit` の番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exit(pub u64);

/// `NSBundle` のクラスの番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bundle(pub u64);
