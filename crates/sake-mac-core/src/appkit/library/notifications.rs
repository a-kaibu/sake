//! `NSNotificationCenter` と `NSNotification` のメソッドの表。

use super::{Assembly, CenterMethod, Method, Methods, NoteMethod, methods};

/// `assembly` にメソッドの呼び口を置いて、知らせ、通知センター、通知センターのクラスの表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 3] {
    let note = methods([
        (b"name", assembly.ask(Method::Note(NoteMethod::Name))),
        (b"object", assembly.ask(Method::Note(NoteMethod::Object))),
        (b"userInfo", assembly.ask(Method::Note(NoteMethod::UserInfo))),
    ]);
    let post = assembly.posting();
    let center = methods([
        (b"addObserver:selector:name:object:", assembly.ask_with_fourth(Method::Center(CenterMethod::Add))),
        (b"removeObserver:", assembly.ask(Method::Center(CenterMethod::Remove))),
        (b"postNotificationName:object:", post),
    ]);
    let center_class = methods([(b"defaultCenter", assembly.ask(Method::Center(CenterMethod::Default)))]);
    [note, center, center_class]
}

/// `NSNotificationCenter` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CenterMethod {
    /// `+defaultCenter`
    Default,
    /// `-addObserver:selector:name:object:`
    Add,
    /// `-removeObserver:`
    Remove,
    /// `-postNotificationName:object:`
    Post,
}

/// `NSNotification` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteMethod {
    /// `-name`
    Name,
    /// `-object`
    Object,
    /// `-userInfo`
    UserInfo,
}
