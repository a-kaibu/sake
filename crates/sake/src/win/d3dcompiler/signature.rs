//! 署名の区画 (ISGN・OSGN・PCSG とその新しい版) から、入力・出力・パッチの定数の並びを読む。

use super::body::Body;
use super::part::Tag;
use super::resources::{Name, name};

/// 署名の一つの要素。
#[derive(Debug)]
pub(super) struct Parameter {
    /// 意味の名前。
    pub(super) name: Name,
    /// 意味の番号。
    pub(super) index: u32,
    /// レジスタの番号。
    pub(super) register: u32,
    /// 決まった意味 (D3D_NAME)。
    pub(super) system: u32,
    /// 要素の型。
    pub(super) component: u32,
    /// 使う要素と、いつも読む (決して書かない) 要素。
    pub(super) masks: u16,
    /// 流れの番号。
    pub(super) stream: u32,
    /// 最小の精度。
    pub(super) precision: u32,
}

/// 印 `tag` の区画の、要素の前に流れの番号が、後ろに最小の精度が付くか。
///
/// # 契約
/// - 後: 末尾が 5 と 1 の印だけ流れの番号が付き、1 の印だけ精度が付く @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (署名でない印は付かない)
#[flux_rs::spec(fn([u8; _]) -> (bool, bool))]
const fn extended(tag: Tag) -> (bool, bool) {
    match tag[3] {
        b'5' => (true, false),
        b'1' => (true, true),
        _ => (false, false),
    }
}

/// 画素シェーダーの、決まった意味の番号が 0 で入っている要素の、名前 `text` からの番号 (D3D_NAME)。
///
/// # 契約
/// - 後: 大文字と小文字を分けずに比べた、決まった名前の番号。他の名前は 0 @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_pixel_names)
///
/// 篩型で絞らない: 名前はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u8]) -> u32)]
pub(super) fn pixel_system(text: &[u8]) -> u32 {
    const NAMES: [(&[u8], u32); 7] = [
        (b"SV_Target", 0x40),
        (b"SV_Depth", 0x41),
        (b"SV_Coverage", 0x42),
        (b"SV_DepthGreaterEqual", 0x43),
        (b"SV_DepthLessEqual", 0x44),
        (b"SV_StencilRef", 0x45),
        (b"SV_InnerCoverage", 0x46),
    ];
    for (known, number) in NAMES {
        if text.eq_ignore_ascii_case(known) {
            return number;
        }
    }
    0
}

/// 印 `tag` の一つの要素のバイト数。
///
/// # 契約
/// - 後: 24 に、流れの番号と精度のそれぞれ 4 を足した数 @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (署名でない印は 24)
#[flux_rs::spec(fn([u8; _]) -> u32)]
const fn stride(tag: Tag) -> u32 {
    match extended(tag) {
        (false, false) => 24,
        (true, false) | (false, true) => 28,
        (true, true) => 32,
    }
}

/// 中身の先頭から入れ物の終わりまで `room` バイトある、印 `tag` の区画に、要素 `count` 個の署名が入るか。
///
/// # 契約
/// - 後: 0 個ならいつも、1 個以上なら先頭の 2 語と要素が入れ物の終わりを越えなければ。Windows は区画の終わりは見ない @kani(d3dcompiler_signature_sizes) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数も大きさもどの値でも (64 ビットで比べるので溢れない)
#[flux_rs::spec(fn(u32, [u8; _], usize) -> bool)]
pub(super) const fn holds(count: u32, tag: Tag, room: usize) -> bool {
    count == 0 || (count as u64).saturating_mul(stride(tag) as u64).saturating_add(8) <= room as u64
}

/// 印 `tag` の署名を、区画の先頭から入れ物の終わりまでの `body` から読む。
///
/// # 契約
/// - 拒む: 数が無いか、入れ物の外を指せば `None`
/// - 後: 記録の順の要素。画素シェーダー (`pixel`) では、決まった意味の番号が 0 の要素の番号を名前から決める @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (壊れた区画を拒むのが仕事)
#[flux_rs::spec(fn(&Body, [u8; _], bool) -> Option<Vec<Parameter>>)]
pub(super) fn read_signature(body: &Body<'_>, tag: Tag, pixel: bool) -> Option<Vec<Parameter>> {
    let count = body.word(0)?;
    let mut parameters = Vec::new();
    if count == 0 {
        return Some(parameters);
    }
    let table = body.word(4)?;
    let (streamed, precise) = extended(tag);
    for number in 0..count {
        let at = Body::entry(table, stride(tag), number)?;
        let (stream, at) = if streamed { (body.word(at)?, at.checked_add(4)?) } else { (0, at) };
        let [label, index, system, component, register, masks] = body.words(at)?;
        let [used, always, _, _] = masks.to_le_bytes();
        let name = name(body, label)?;
        parameters.push(Parameter {
            system: if pixel && system == 0 { pixel_system(&name.text) } else { system },
            name,
            index,
            register,
            component,
            masks: u16::from_le_bytes([used, always]),
            stream,
            precision: if precise { body.word(at.checked_add(24)?)? } else { 0 },
        });
    }
    Some(parameters)
}
