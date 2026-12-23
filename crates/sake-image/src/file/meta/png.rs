//! PNG の塊。IHDR・PLTE・IDAT・IEND・tRNS・pHYs のほかの全ての塊を、IEND まで並べる。検査の数は見ない。

use std::rc::Rc;

use super::super::inflate::{End, inflate};
use super::super::png::SIGNATURE;
use super::{Block, Entry, Item, Kind, Name, Value, block, text, unknown};

/// 名前の長さの上限。iTXt の名前は、ここまでに切る。
const LONGEST: usize = 79;
/// cHRM の値の名前と、長さの違う塊の値。
const COLORS: [(&str, u32); 8] = [
    ("WhitePointX", 31270),
    ("WhitePointY", 32900),
    ("RedX", 64000),
    ("RedY", 33000),
    ("GreenX", 30000),
    ("GreenY", 60000),
    ("BlueX", 15000),
    ("BlueY", 6000),
];

/// 塊と、最後に読んだ塊の頭 (長さと名前) の終わり。次の塊の頭が揃わなければ、その始まり。
///
/// # 契約
/// - 後: 検査の数まで揃った塊だけを、ファイルの順に並べる @test(blocks_match_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> (Vec<Entry>, usize))]
pub(super) fn blocks(data: &[u8]) -> (Vec<Entry>, usize) {
    let mut found = Vec::new();
    let mut rest = data.get(SIGNATURE.len()..).unwrap_or(&[]);
    let mut end = data.len().saturating_sub(rest.len());
    while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
        end = data.len().saturating_sub(after.len());
        let Ok(length) = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])) else { break };
        let name = [n0, n1, n2, n3];
        let Some(body) = after.get(..length).filter(|_| after.len().saturating_sub(length) >= 4) else { break };
        match &name {
            b"IEND" => break,
            b"IHDR" | b"PLTE" | b"IDAT" | b"tRNS" | b"pHYs" => {}
            _ => found.push(chunk(name, body, rest.get(..length.saturating_add(8)).unwrap_or(&[]))),
        }
        rest = after.get(length.saturating_add(4)..).unwrap_or(&[]);
        end = data.len().saturating_sub(rest.len());
    }
    (found, end)
}

/// 名前 `name` の塊。`raw` は長さと名前と中身。
///
/// # 契約
/// - 後: 知っている名前なら値を読んだ塊、ほかは中身を読まない塊 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn([u8; 4], &[u8], &[u8]) -> Entry)]
fn chunk(name: [u8; 4], body: &[u8], raw: &[u8]) -> Entry {
    match &name {
        b"sRGB" => block(Kind::Srgb, vec![("RenderingIntent", Value::Byte(match body {
            &[intent @ 0..=3] => intent,
            _ => 0,
        }))]),
        b"gAMA" => block(Kind::Gama, vec![("ImageGamma", Value::Long(<[u8; 4]>::try_from(body).map_or(45455, u32::from_be_bytes)))]),
        b"cHRM" => colors(body),
        b"tEXt" => texts(body),
        b"bKGD" => block(Kind::Bkgd, vec![("BackgroundColor", match *body {
            [index] => Value::Byte(index),
            [high, low] => Value::Short(u16::from_be_bytes([high, low])),
            [_, _, _, _, _, _] => Value::Shorts(shorts(body)),
            _ => Value::Empty,
        })]),
        b"tIME" => time(body),
        b"iTXt" => international(body),
        b"hIST" => block(Kind::Hist, vec![("Frequencies", Value::Shorts(if body.len().is_multiple_of(2) { shorts(body) } else { Vec::new() }))]),
        b"iCCP" => profile(body),
        _ => unknown(raw),
    }
}

/// 大きい桁からの 16 ビットの数の並び。
///
/// # 契約
/// - 後: 2 バイトごとの数。余りの 1 バイトは捨てる @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Vec<u16>)]
fn shorts(body: &[u8]) -> Vec<u16> {
    body.as_chunks::<2>().0.iter().map(|&pair| u16::from_be_bytes(pair)).collect()
}

/// cHRM。
///
/// # 契約
/// - 後: 八つの数。長さが違えば決まった値 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Entry)]
fn colors(body: &[u8]) -> Entry {
    let given = if body.len() == 32 { body.as_chunks::<4>().0 } else { &[] };
    let mut items = Vec::new();
    for (at, &(name, usual)) in COLORS.iter().enumerate() {
        items.push((name, Value::Long(given.get(at).map_or(usual, |&word| u32::from_be_bytes(word)))));
    }
    block(Kind::Chrm, items)
}

/// tEXt。
///
/// # 契約
/// - 後: 初めの NUL までの名前と、その後の文字列。NUL が無ければ値の無い壊れた塊、名前が [`LONGEST`] を超えれば値の無い塊 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Entry)]
fn texts(body: &[u8]) -> Entry {
    let key = text(body);
    let value = body.get(key.len().saturating_add(1)..);
    let mut items = Vec::new();
    if let Some(value) = value
        && key.len() <= LONGEST
    {
        items.push(Item { name: Name::Text(key), value: Value::Text(text(value)) });
    }
    Entry::Block(Rc::new(Block { kind: Kind::Text, items, broken: value.is_none() }))
}

/// tIME。
///
/// # 契約
/// - 後: 年から秒まで。範囲の外の月と日は 1、時と分と秒は 0。長さが違えば全てが範囲の外の塊と年 0 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Entry)]
fn time(body: &[u8]) -> Entry {
    let [y1, y0, month, day, hour, minute, second] = body.first_chunk::<7>().filter(|_| body.len() == 7).copied().unwrap_or_default();
    let from_one = |value: u8, last: u8| Value::Byte(if (1..=last).contains(&value) { value } else { 1 });
    let from_zero = |value: u8, last: u8| Value::Byte(if value <= last { value } else { 0 });
    block(Kind::Time, vec![
        ("Year", Value::Short(u16::from_be_bytes([y1, y0]))),
        ("Month", from_one(month, 12)),
        ("Day", from_one(day, 31)),
        ("Hour", from_zero(hour, 23)),
        ("Minute", from_zero(minute, 59)),
        ("Second", from_zero(second, 60)),
    ])
}

/// iTXt の中身。
#[derive(Default)]
struct International {
    keyword: Vec<u8>,
    compressed: bool,
    language: Vec<u8>,
    translated: Vec<u16>,
    text: Vec<u16>,
}

/// 初めの NUL の前と後。
///
/// # 契約
/// - 拒む: NUL が無ければ `None` @test(blocks_match_windows)
/// - 後: NUL は前にも後にも入らない @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Option<(&[u8], &[u8])>)]
fn cut(body: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = body.iter().position(|&byte| byte == 0)?;
    Some((body.get(..end)?, body.get(end.checked_add(1)?..)?))
}

/// UTF-8 の文字列の、初めの NUL まで。
///
/// # 契約
/// - 拒む: NUL の後も含めて UTF-8 でなければ `None` @test(blocks_match_windows)
/// - 後: UTF-16 の文字列 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<u16>>)]
fn wide(bytes: &[u8]) -> Option<Vec<u16>> {
    Some(std::str::from_utf8(bytes).ok()?.encode_utf16().take_while(|&unit| unit != 0).collect())
}

impl International {
    /// 中身を読む。
    ///
    /// # 契約
    /// - 拒む: 空の名前・足りない区切り・1 を超える旗・知らない圧縮・解けない中身・UTF-8 でない文字列は `None` @test(blocks_match_windows)
    /// - 後: 名前・旗・言語・訳した名前・文字列 @test(blocks_match_windows)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&[u8]) -> Option<Self>)]
    fn read(body: &[u8]) -> Option<International> {
        let (keyword, rest) = cut(body)?;
        let (&[flag, method], rest) = rest.split_first_chunk::<2>()?;
        if keyword.is_empty() || flag > 1 || flag == 1 && method != 0 {
            return None;
        }
        let (language, rest) = cut(rest)?;
        let (translated, rest) = cut(rest)?;
        let text = if flag == 1 && !rest.is_empty() {
            let flow = inflate(rest, &[], usize::MAX);
            if flow.end != End::Whole || flow.data.is_empty() {
                return None;
            }
            wide(&flow.data)?
        } else {
            wide(rest)?
        };
        Some(International { keyword: keyword.to_vec(), compressed: flag == 1, language: language.to_vec(), translated: wide(translated)?, text })
    }
}

/// iTXt。
///
/// # 契約
/// - 後: 五つの値と、空の XMP の塊。読めない中身は全て空。XMP の名前の塊は `Unmeasured` @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Entry)]
fn international(body: &[u8]) -> Entry {
    let International { keyword, compressed, language, translated, text } = International::read(body).unwrap_or_default();
    if keyword == b"XML:com.adobe.xmp" {
        return Entry::Unmeasured;
    }
    block(Kind::Itxt, vec![
        ("Keyword", Value::Text(keyword.get(..LONGEST).unwrap_or(&keyword).to_vec())),
        ("CompressionFlag", Value::Byte(u8::from(compressed))),
        ("LanguageTag", Value::Text(language)),
        ("TranslatedKeyword", Value::Wide(translated)),
        ("TextEntry", Value::Wide(text)),
        ("xmp", Value::Block(Rc::new(Block { kind: Kind::Xmp, items: Vec::new(), broken: false }))),
    ])
}

/// iCCP。
///
/// # 契約
/// - 後: 中身が空なら空のプロファイル。中身があれば、Windows は塊の数が中身によって変わるので `Unmeasured` @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
#[flux_rs::spec(fn(&[u8]) -> Entry)]
fn profile(body: &[u8]) -> Entry {
    if !body.is_empty() {
        return Entry::Unmeasured;
    }
    block(Kind::Iccp, vec![("ProfileName", Value::Text(b"ICC Profile".to_vec())), ("ProfileData", Value::Bytes(Vec::new()))])
}
