//! NE の資源を PE の資源の形にして、32 ビットの資源の関数で読めるようにする。読み込んだ資源の数えも持つ
//! (FindResource・LoadResource・LockResource・FreeResource)。

use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_win16::menu::Widen;
use sake_win16::ne::{Id, Image};

use sake_pe::{Data, Key, Resources};
use sake_save::Save;

/// RT_MENU
const MENU: u16 = 4;
/// RT_DIALOG。
const DIALOG: u16 = 5;
/// RT_STRING
const STRING: u16 = 6;

/// 中身を取り出した資源。
#[derive(Debug)]
pub struct Resource {
    kind: Id,
    name: Id,
    bytes: Vec<u8>,
}

/// 実行ファイル `exe` の `image` の資源の中身。
///
/// # 契約
/// - 後: ファイルの中にある資源の中身を、表の順に並べる @test(sake::win16gui resources_are_found_by_name)
#[must_use]
pub fn extract(image: &Image, exe: &[u8]) -> Vec<Resource> {
    image.resources.iter().filter_map(|resource| {
        let bytes = exe.get(resource.start..resource.start.checked_add(resource.len)?)?.to_vec();
        Some(Resource { kind: resource.kind.clone(), name: resource.name.clone(), bytes })
    }).collect()
}

/// 番号か、大文字にした名前。
///
/// # 契約
/// - 後: 番号か、大文字にした名前 @test(sake::win16gui resources_are_found_by_name)
fn key(id: &Id) -> Key {
    match id {
        Id::Number(number) => Key::Id(*number),
        Id::Name(name) => Key::Name(name.bytes().iter().map(|byte| u16::from(byte.to_ascii_uppercase())).collect()),
    }
}

/// 長さの前に付いた 16 個の文字列を UTF-16 にする。
///
/// # 契約
/// - 拒む: 途中で終わるか、変えられない文字なら `None`
/// - 後: 16 個の、長さの付いた UTF-16 @test(sake::win16gui resources_are_found_by_name)
fn strings<W: Widen>(bytes: &[u8], ansi: &W) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = bytes;
    for _ in 0..16 {
        let (len, tail) = rest.split_first()?;
        let (text, tail) = tail.split_at_checked(usize::from(*len))?;
        let units = ansi.widen(text)?;
        out.extend(u16::try_from(units.len()).ok()?.to_le_bytes());
        out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        rest = tail;
    }
    Some(out)
}

/// 全ての資源の中身を並べたイメージと、その表。
///
/// # 契約
/// - 拒む: 変えられない文字列か、32 ビットに収まらない長さなら `None`
/// - 後: 16 バイトごとに揃えた中身と、それを指す表と、表の葉ごとのファイルのままの中身の範囲 @test(sake::win16gui resources_are_found_by_name)
pub fn image<W: Widen>(resources: &[Resource], ansi: &W) -> Option<(Vec<u8>, Resources, BTreeMap<u32, Stored>)> {
    // 頭の一段は、資源の番地が基底そのものにならないように空ける。
    let mut bytes = vec![0; 16];
    let mut entries: BTreeMap<(Key, Key), Vec<Data>> = BTreeMap::new();
    let mut stored = BTreeMap::new();
    for resource in resources {
        let body = match resource.kind {
            Id::Number(STRING) => strings(&resource.bytes, ansi)?,
            Id::Number(MENU) => sake_win16::menu::widened(&resource.bytes, ansi)?,
            Id::Number(DIALOG) => sake_win16::dialog::widened(&resource.bytes, ansi)?,
            Id::Number(_) | Id::Name(_) => resource.bytes.clone(),
        };
        let rva = u32::try_from(bytes.len()).ok()?;
        let size = u32::try_from(body.len()).ok()?;
        entries.entry((key(&resource.kind), key(&resource.name))).or_default().push(Data { language: 0, rva, size, entry: rva });
        // HRSRC の指す位置で資源を見分けるので、空の資源も一段を占める。
        let start = bytes.len();
        bytes.extend_from_slice(&body);
        bytes.resize(bytes.len().max(start.checked_add(1)?).next_multiple_of(16), 0);
        // LoadResource はファイルのままの中身を渡すので、形を変えたものは後ろに元の中身も置く。
        let original = if body == resource.bytes {
            rva
        } else {
            let at = u32::try_from(bytes.len()).ok()?;
            bytes.extend_from_slice(&resource.bytes);
            bytes.resize(bytes.len().next_multiple_of(16), 0);
            at
        };
        stored.insert(rva, Stored { rva: original, len: u32::try_from(resource.bytes.len()).ok()? });
    }
    Some((bytes, Resources::of(entries), stored))
}

/// ファイルの中の資源の中身の、置いたイメージの中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stored {
    /// イメージの基底からの位置。
    #[save(1)]
    pub rva: u32,
    /// バイト数。
    #[save(2)]
    pub len: u32,
}

impl Stored {
    /// 基底 `base` のイメージの中の番地。
    #[must_use]
    pub const fn at(self, base: Va) -> Va {
        base.wrapping_add(self.rva)
    }
}

/// 基底 `base` のイメージの中の、HRSRC `info` の指す位置。
///
/// # 契約
/// - 拒む: 基底より前なら `None`
/// - 後: 基底からの位置 @test(a_stored_place_and_its_address_agree)
#[must_use]
pub const fn place(base: Va, info: u32) -> Option<u32> {
    info.checked_sub(base.get())
}

/// 読み込んでいる資源の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Loaded {
    /// 塊のハンドル。
    #[save(1)]
    handle: u32,
    /// 読み込んで返していない回数。
    #[save(2)]
    users: u32,
}

/// 資源の中身の場所と、読み込んでいる塊。
#[derive(Debug, Default, Save)]
pub struct Loadable {
    /// HRSRC の指す位置 (イメージの基底から) ごとの、ファイルのままの中身。
    #[save(1)]
    stored: BTreeMap<u32, Stored>,
    /// HRSRC の指す位置ごとの、読み込んだ塊。
    #[save(2)]
    loaded: BTreeMap<u32, Loaded>,
}

impl Loadable {
    /// 中身の場所が `stored` の、何も読み込んでいないもの。
    #[flux_rs::spec(fn(BTreeMap<u32, Stored>) -> Loadable)]
    #[must_use]
    pub const fn new(stored: BTreeMap<u32, Stored>) -> Loadable {
        Loadable { stored, loaded: BTreeMap::new() }
    }

    /// 読み込んだことのある資源 `rva` の塊のハンドル。返す回数が一つ増える。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいなければ `None`
    /// - 後: [`Loadable::placed`] に渡したハンドル @test(a_resource_lives_as_long_as_its_users)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub fn again(&mut self, rva: u32) -> Option<u32> {
        let loaded = self.loaded.get_mut(&rva)?;
        loaded.users = loaded.users.saturating_add(1);
        Some(loaded.handle)
    }

    /// HRSRC の指す位置 `rva` の、ファイルのままの中身。
    #[must_use]
    pub fn stored(&self, rva: u32) -> Option<Stored> {
        self.stored.get(&rva).copied()
    }

    /// 資源 `rva` を塊 `handle` に読み込んだ。
    #[flux_rs::spec(fn(&mut Self, u32, Block))]
    pub fn placed(&mut self, rva: u32, Block(handle): Block) {
        self.loaded.insert(rva, Loaded { handle, users: 1 });
    }

    /// 塊 `handle` の資源を一度返す。
    ///
    /// # 契約
    /// - 後: 読み込んだ回数だけ返すと [`Freed::Gone`] になり、忘れる @test(a_resource_lives_as_long_as_its_users)
    #[flux_rs::spec(fn(&mut Self, u32) -> Freed)]
    pub fn free(&mut self, handle: u32) -> Freed {
        let Some((&rva, loaded)) = self.loaded.iter_mut().find(|(_, loaded)| loaded.handle == handle) else { return Freed::Unknown };
        loaded.users = loaded.users.saturating_sub(1);
        if loaded.users > 0 {
            return Freed::Used;
        }
        self.loaded.remove(&rva);
        Freed::Gone
    }
}

/// 資源を読み込んだ塊のハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block(pub u32);

/// 資源を返した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freed {
    /// 読み込んだ資源の塊でない。
    Unknown,
    /// まだ使っている。
    Used,
    /// もう使わない。塊を空ける。
    Gone,
}

#[cfg(test)]
mod tests;
