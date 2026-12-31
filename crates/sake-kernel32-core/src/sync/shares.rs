//! NT ハンドルで共有する資源 (IDXGIResource1::CreateSharedHandle) の、ハンドルと名前。
//!
//! 名前は他の種類と一つの名前空間を分け合う。資源の名前は大文字と小文字を区別せずに比べるが、イベントなどの名前の呼び出しは区別する
//! (guest/d3d11nthandle.golden の named.*・event.*)。最後のハンドルが閉じると名前が消える。

use sake_winapi::args::Handle;

use crate::handles::{Handles, Object, SharedRef};
use crate::sync::{ObjectName, Objects, ShareKey, Shared};

#[cfg(test)]
mod tests;

/// 作るハンドルの求め。
#[derive(Clone, Debug)]
pub struct Publication {
    /// 名前。
    pub name: Option<ObjectName>,
    /// ハンドルの権利。
    pub access: u32,
    /// 子のプロセスが受け継ぐか。
    pub inherited: bool,
}

/// 作った答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Published {
    /// 新しいハンドルと鍵。
    Made(Handle, ShareKey),
    /// 同じ名前の物がある。
    Exists,
    /// ハンドルか番号が尽きた。
    Exhausted,
}

/// 共有の資源の新しいオブジェクトと、その最初のハンドル。
///
/// # 契約
/// - 拒む: 名前の表に登録できなければ失敗の理由
/// - 後: 大文字と小文字を区別せず同じ名前の物があれば `Exists` で何も変えない。無ければハンドルの数 1 で登録する @test(tests::a_shared_name_blocks_every_case)
///
/// # Errors
/// 上の拒む場合。
pub fn publish(handles: &mut Handles, objects: &mut Objects, Publication { name, access, inherited }: Publication) -> Result<Published, &'static str> {
    if name.as_ref().is_some_and(|name| objects.find_any_case(name, |_| true).is_some()) {
        return Ok(Published::Exists);
    }
    let Some(key) = objects.next_share() else { return Ok(Published::Exhausted) };
    let Some(handle) = handles.insert(Object::Shared(SharedRef { key, access })) else { return Ok(Published::Exhausted) };
    handles.set_inherited(handle, inherited);
    objects.insert(Shared::Resource(key), name)?;
    Ok(Published::Made(handle, key))
}

/// 名前 `name` の共有の資源。
///
/// # 契約
/// - 後: ちょうどその名前が他の種類の物なら None。他は大文字と小文字を区別しない同じ名前の共有の資源 @test(tests::a_shared_name_blocks_every_case)
#[must_use]
pub fn named(objects: &Objects, name: &ObjectName) -> Option<ShareKey> {
    let resource = |object| matches!(object, Shared::Resource(_));
    match objects.find(name).or_else(|| objects.find_any_case(name, resource))? {
        Shared::Resource(key) => Some(key),
        Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_) | Shared::Timer(_) | Shared::Section(_) => None,
    }
}
