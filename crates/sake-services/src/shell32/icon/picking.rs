//! 資源の表とアイコンのファイルから、番号の指すアイコンを選ぶ (guest/iconnumbers.golden)。

use sake::pe::{Data, Key, Resources};
use sake_shell32_core::extract::icons::{Picked, Planes, group_image, ico_count, ico_image, mono_icon, pick};

/// アイコンの像の種類 (RT_ICON)。
const RT_ICON: Key = Key::Id(3);
/// アイコンの組の種類 (RT_GROUP_ICON)。
const RT_GROUP_ICON: Key = Key::Id(14);

/// 番号の指すアイコン。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// 資源はあるがアイコンの組が無い。
    NoGroups,
    /// -1: 組の数。
    Count(u32),
    /// 無い番号。
    Out,
    /// 組の名前 (ファイルには無い) と、読めていれば描ける面。
    Icon(Option<Key>, Option<[Vec<u8>; 2]>),
}

/// 資源の表 `resources` の組のうち番号 `index` の指すもの。`read` は資源の中身を読む。
///
/// # 契約
/// - 拒む: 中身の読めない組は `None`
/// - 後: [`pick`] の指す組と、像が一つの 32x32 の白黒の組ならその面 @test(sake::guests iconnumbers::the_default_host_matches_windows) @test(sake::guests iconnone::the_default_host_matches_windows)
pub(super) fn from_resources(resources: &Resources, index: u32, mut read: impl FnMut(Data) -> Option<Vec<u8>>) -> Option<Found> {
    let names = resources.names(&RT_GROUP_ICON);
    if names.is_empty() {
        return Some(Found::NoGroups);
    }
    let ids: Vec<Option<u16>> = names.iter().map(|name| match name {
        Key::Id(id) => Some(*id),
        Key::Name(_) => None,
    }).collect();
    Some(match pick(&ids, index) {
        Picked::Count(count) => Found::Count(count),
        Picked::Out => Found::Out,
        Picked::Group(at) => {
            let name = names.get(at).copied()?;
            let group = read(*resources.languages(&RT_GROUP_ICON, name).first()?)?;
            let drawable = match group_image(&group).and_then(|id| resources.languages(&RT_ICON, &Key::Id(id)).first().copied()) {
                Some(data) => mono_icon(&read(data)?).map(Planes::into_pair),
                None => None,
            };
            Found::Icon(Some(name.clone()), drawable)
        }
    })
}

/// アイコンのファイル `file` の番号 `index` の指すもの。像が二つ以上のファイルは測っていないので `None`。
///
/// # 契約
/// - 拒む: アイコンのファイルでないか像が一つでなければ `None`
/// - 後: -1 は 1、0 と -1 の他の負の数はその像、正の数は無い番号 @test(sake::guests iconnumbers::the_default_host_matches_windows)
pub(super) fn from_ico(file: &[u8], index: u32) -> Option<Found> {
    if ico_count(file)? != 1 {
        return None;
    }
    Some(match index.cast_signed() {
        -1 => Found::Count(1),
        1.. => Found::Out,
        _ => Found::Icon(None, ico_image(file, 0).and_then(mono_icon).map(Planes::into_pair)),
    })
}

/// PE のファイル `file` のイメージの内容と資源の表。
///
/// # 契約
/// - 拒む: 読めない PE は `None`
/// - 後: 32 ビットか 64 ビットの実行ファイルか DLL の内容と資源の表 (無ければ `None`) @test(sake::guests iconnumbers::the_default_host_matches_windows)
pub(super) fn image_of(file: &[u8]) -> Option<(Vec<u8>, Option<Resources>)> {
    if let Ok(image) = sake::pe::parse::<u32>(file).or_else(|_| sake::pe::parse_dll::<u32>(file)) {
        return Some((image.contents, image.resources));
    }
    match sake::pe::parse::<u64>(file).or_else(|_| sake::pe::parse_dll::<u64>(file)) {
        Ok(image) => Some((image.contents, image.resources)),
        Err(_) => None,
    }
}
