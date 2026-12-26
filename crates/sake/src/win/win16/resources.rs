//! NE の資源を PE の資源の形にして、32 ビットの資源の関数で読めるようにする。

use sake_ordered::BTreeMap;

use sake_win16::menu::Widen;
use sake_win16::ne::{Id, Image};

use crate::pe::{Data, Key, Resources};
use crate::run::CodePage;
use crate::win::kernel32::codepage::wide;
use super::resload::Stored;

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
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn extract(image: &Image, exe: &[u8]) -> Vec<Resource> {
    image.resources.iter().filter_map(|resource| {
        let bytes = exe.get(resource.start..resource.start.checked_add(resource.len)?)?.to_vec();
        Some(Resource { kind: resource.kind.clone(), name: resource.name.clone(), bytes })
    }).collect()
}

/// 番号か、大文字にした名前。
///
/// # 契約
/// - 後: 番号か、大文字にした名前 @test(sake::win16gui resources_are_found_by_name)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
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
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
fn strings(bytes: &[u8], code_page: CodePage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = bytes;
    for _ in 0..16 {
        let (len, tail) = rest.split_first()?;
        let (text, tail) = tail.split_at_checked(usize::from(*len))?;
        let units = wide(text, code_page)?;
        out.extend(u16::try_from(units.len()).ok()?.to_le_bytes());
        out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        rest = tail;
    }
    Some(out)
}

/// プロセスのコードページで ANSI の文字列を UTF-16 にする。
struct Ansi(CodePage);

impl Widen for Ansi {
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>> {
        wide(text, self.0)
    }
}

/// 全ての資源の中身を並べたイメージと、その表。
///
/// # 契約
/// - 拒む: 変えられない文字列か、32 ビットに収まらない長さなら `None`
/// - 後: 16 バイトごとに揃えた中身と、それを指す表と、表の葉ごとのファイルのままの中身の範囲 @test(sake::win16gui resources_are_found_by_name)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
pub(super) fn image(resources: &[Resource], code_page: CodePage) -> Option<(Vec<u8>, Resources, BTreeMap<u32, Stored>)> {
    // 頭の一段は、資源の番地が基底そのものにならないように空ける。
    let mut bytes = vec![0; 16];
    let mut entries: BTreeMap<(Key, Key), Vec<Data>> = BTreeMap::new();
    let mut stored = BTreeMap::new();
    for resource in resources {
        let body = match resource.kind {
            Id::Number(STRING) => strings(&resource.bytes, code_page)?,
            Id::Number(MENU) => sake_win16::menu::widened(&resource.bytes, &Ansi(code_page))?,
            Id::Number(DIALOG) => sake_win16::dialog::widened(&resource.bytes, &Ansi(code_page))?,
            Id::Number(_) | Id::Name(_) => resource.bytes.clone(),
        };
        let rva = u32::try_from(bytes.len()).ok()?;
        let size = u32::try_from(body.len()).ok()?;
        entries.entry((key(&resource.kind), key(&resource.name))).or_default().push(Data { language: 0, rva, size, entry: rva });
        bytes.extend_from_slice(&body);
        bytes.resize(bytes.len().next_multiple_of(16), 0);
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
