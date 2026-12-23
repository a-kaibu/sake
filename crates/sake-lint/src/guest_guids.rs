//! 規則 `guest-guids`: ゲストの C に書いた GUID は、同じ物なら全部のゲストで同じ値。
//!
//! GUID を一桁書き誤ったゲストは、Windows でも sake でも E_NOINTERFACE を答えて一致し、測ったつもりの方法を一度も呼ばない。
//! 同じ名前 (`IID_`・`GUID_`・`CLSID_`) に違う値があるか、先頭の 32 ビットが同じで残りの違う GUID があれば、どちらかが書き誤り。
//! 知らない GUID を渡すためのでたらめの値の名前には `BOGUS` を入れ、この規則から外す。

use std::collections::BTreeMap;

use crate::{Repo, Report, Rule};

/// 同じ値でなければならない名前の頭。
const NAMED: [&str; 3] = ["IID_", "GUID_", "CLSID_"];
/// でたらめの値の名前に入れる語。
const MADE_UP: &str = "BOGUS";

/// 先頭の 32 ビットが同じでも、どちらも Windows の本物の GUID の組。
/// IWICBitmapFrameDecode (guest/wicdecoder.golden で frame の問い合わせに成功する) と、IWICBitmapSourceTransform (Windows の
/// 拡大縮小と回転が、ゲストの作った画像元へこの値を尋ねる。guest/wicorder.golden)。
const ALIKE: [[u32; 11]; 2] = [
    [0x3b16_811b, 0x6a43, 0x4ec9, 0xa8, 0x13, 0x3d, 0x93, 0x0c, 0x13, 0xb9, 0x40],
    [0x3b16_811b, 0x6a43, 0x4ec9, 0xb7, 0x13, 0x3d, 0x5a, 0x0c, 0x13, 0xb9, 0x40],
];

/// 宣言 1 つの名前と、11 個の数。
struct Declared {
    line: usize,
    name: String,
    value: Vec<u32>,
}

/// C の整数。
fn number(word: &str) -> Option<u32> {
    let word = word.trim().trim_end_matches(['u', 'U', 'l', 'L']);
    match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None => word.parse().ok(),
    }
}

/// 一行の `GUID 名前 = {…};`。
fn declared(line: usize, text: &str) -> Option<Declared> {
    let (_, rest) = text.split_once("const GUID ")?;
    let (name, value) = rest.split_once(" = {")?;
    let value: Vec<u32> = value.split_once(';')?.0.split(['{', '}', ',']).filter_map(number).collect();
    (value.len() == 11 && NAMED.iter().any(|head| name.starts_with(head)) && !name.contains(MADE_UP)).then(|| Declared { line, name: name.to_owned(), value })
}

/// 名前と先頭の 32 ビットのどちらからも、値が一つに決まる。
fn guest_guids(repo: &Repo, report: &mut Report) {
    let mut names: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut heads: BTreeMap<Option<u32>, Vec<u32>> = BTreeMap::new();
    for ending in [".c", ".h"] {
        for (path, text) in repo.under("guest/", ending) {
            for Declared { line, name, value } in text.lines().enumerate().filter_map(|(at, text)| declared(at.saturating_add(1), text)) {
                // 全てが 0 の GUID (GUID_NULL) の先頭は IID_IUnknown と同じ 0 だが、書き誤りではない。
                let null = value.iter().all(|&word| word == 0);
                if !null && *heads.entry(value.first().copied()).or_insert_with(|| value.clone()) != value && !ALIKE.iter().any(|known| value == known) {
                    report.add(path, line, format!("{name} は、先頭の 32 ビットの同じほかのゲストの GUID と残りが違う: どちらかの書き誤り (でたらめの値なら名前に {MADE_UP} を入れる)"));
                }
                if *names.entry(name.clone()).or_insert_with(|| value.clone()) != value {
                    report.add(path, line, format!("{name} の値が、ほかのゲストの同じ名前の値と違う"));
                }
            }
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-guids",
    kind: crate::Kind::Structure,
    about: "ゲストの C の GUID (IID_・GUID_・CLSID_) は、同じ名前なら全部のゲストで同じ値で、先頭の 32 ビットが同じなら残りも同じ (書き誤ると E_NOINTERFACE どうしで一致し、何も測らない)",
    check: guest_guids,
    breaks: &[
        |repo| repo.edit("guest/d3dver.c", |text| text.replace("IID_DD7 = {0x15e65ec0,", "IID_DD7 = {0x15e65ec1,")),
        |repo| repo.edit("guest/d3dver.c", |text| text.replace("IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}}", "IID_LAST = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5c}}")),
        |repo| repo.edit("guest/wicdecoder.c", |text| text.replace("{0xb7, 0x13, 0x3d, 0x5a, 0x0c", "{0xb7, 0x13, 0x3d, 0x5b, 0x0c")),
        |repo| repo.append("guest/ddroots.h", "static const GUID GUID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x65}};\n"),
    ],
};
