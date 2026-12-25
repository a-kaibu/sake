//! 組み込み関数とメソッドの表。

mod buffers;
mod plain;
mod special;
mod textures;

use crate::kinds::Class;
use crate::overload::Entry;

/// 組み込み関数 `name`。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 組み込み関数 `name` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[u8]) -> Option<&Entry>)]
pub(super) fn intrinsic(name: &[u8]) -> Option<&'static Entry> {
    plain::PLAIN.iter().chain(&special::SPECIAL).find(|entry| entry.name.as_bytes() == name)
}

/// 種類 `class` の物のメソッド `name`。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 種類 `class` の物のメソッド `name` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
// Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
#[flux_rs::trusted]
#[flux_rs::spec(fn(Class, &[u8]) -> Option<&Entry>)]
pub(super) fn method(class: Class, name: &[u8]) -> Option<&'static Entry> {
    let all = textures::TEXTURES.iter().chain(&buffers::BUFFERS);
    all.filter(|(classes, _)| classes.contains(&class)).map(|(_, entry)| entry).find(|entry| entry.name.as_bytes() == name)
}

/// 種類 `class` の物がメソッドを持つか。
///
/// # 契約
/// - 後: 種類 `class` の物がメソッドを持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Class) -> bool)]
pub(super) fn active(class: Class) -> bool {
    textures::TEXTURES.iter().chain(&buffers::BUFFERS).any(|(classes, _)| classes.contains(&class))
}
