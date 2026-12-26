//! シェーダーのコード (語の列) を読む D3DX 9 の関数の答え (guest/d3dxshader.golden)。
//!
//! コードは版の語から始まり、終わりの語までが一つ。2.0 からの命令は後ろの語の数を持ち、1.x の命令は最上位のビットの立つ語が引数
//! (定数を置く `def` だけは後ろが値の四語を含む五語)。注釈は下の半分が 0xFFFE の語で、上の半分が後ろの語の数。

use sake_num::host_len;

/// コードの終わりの語。
const END: u32 = 0x0000_FFFF;
/// 定数を置く命令。
const DEF: u32 = 81;
/// 入力や出力のレジスターを宣言する命令。
const DCL: u32 = 31;
/// 注釈の語の下の半分。
const COMMENT: u32 = 0xFFFE;
/// 引数の語に立つビット。
const OPERAND: u32 = 0x8000_0000;
/// 画素シェーダーの版の語の上の半分。
const PIXEL: u32 = 0xFFFF;
/// 頂点シェーダーの版の語の上の半分。
const VERTEX: u32 = 0xFFFE;
/// テクスチャのシェーダー (`TX`) の版の語の上の半分。
const TEXTURE: u32 = 0x5458;
/// 定数の表の注釈の目印。
pub const CONSTANT_TABLE: u32 = u32::from_le_bytes(*b"CTAB");

/// 版の語の上の半分。
const fn family(version: u32) -> u32 {
    version >> 16
}

/// 版の語の大きい番号。
const fn major(version: u32) -> u32 {
    (version >> 8) & 0xFF
}

/// 版の語 `version` のコードで、語 `token` の命令の後ろに決まって続く語の数。1.x の引数の語の数は前もって決まらないので `None`。
///
/// # 契約
/// - 後: 注釈は上の半分の 15 ビット、2.0 からの命令は 24 ビット目からの 4 ビット、1.x の `def` は 5、1.x の他の命令は `None` @test(every_instruction_is_walked) @kani(d3dx_shader_lengths)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn tail(version: u32, token: u32) -> Option<u32> {
    if token & 0xFFFF == COMMENT {
        Some((token >> 16) & 0x7FFF)
    } else if major(version) >= 2 {
        Some((token >> 24) & 0xF)
    } else if token & 0xFFFF == DEF {
        Some(5)
    } else {
        None
    }
}

/// 版の語から終わりの語までを `read` (語の番号から語) で集める。
///
/// # 契約
/// - 拒む: `read` の拒むときは、その拒み
/// - 後: 版の語で始まり、命令の並びの終わりの語で終わる列。語の番号が 32 ビットを越えるコードはそこまで @test(every_instruction_is_walked)
///
/// 篩型で絞らない: 語はどの値でも (終わりの語まで読む)
pub fn gather<E>(mut read: impl FnMut(u32) -> Result<u32, E>) -> Result<Vec<u32>, E> {
    let version = read(0)?;
    let mut words = vec![version];
    let mut at = 1u32;
    loop {
        let token = read(at)?;
        words.push(token);
        let Some(mut next) = at.checked_add(1) else { return Ok(words) };
        if token == END {
            return Ok(words);
        }
        match tail(version, token) {
            Some(length) => {
                for _ in 0..length {
                    words.push(read(next)?);
                    let Some(after) = next.checked_add(1) else { return Ok(words) };
                    next = after;
                }
            }
            None => loop {
                let operand = read(next)?;
                if operand & OPERAND == 0 {
                    break;
                }
                words.push(operand);
                let Some(after) = next.checked_add(1) else { return Ok(words) };
                next = after;
            },
        }
        at = next;
    }
}

/// 命令か注釈の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// 初めの語の、コードの中の番号。
    pub at: usize,
    /// 初めの語。
    pub token: u32,
    /// 後ろの語。
    pub tail: &'a [u32],
}

/// [`gather`] の集めた列 `code` の、命令と注釈を並びの順に。
///
/// # 契約
/// - 後: 版の語と終わりの語の間を、隙間なく分けたもの @test(every_instruction_is_walked)
///
/// 篩型で絞らない: 列はどの値でも (短ければそこまで)
#[must_use]
pub fn items(code: &[u32]) -> Vec<Item<'_>> {
    let mut found = Vec::new();
    let Some((version, mut rest)) = code.split_first() else { return found };
    let mut at = 1usize;
    while let Some((token, after)) = rest.split_first() {
        if *token == END {
            break;
        }
        let length = match tail(*version, *token) {
            Some(length) => host_len(length),
            None => after.iter().take_while(|word| **word & OPERAND != 0).count(),
        };
        let Some((operands, next)) = after.split_at_checked(length) else { break };
        found.push(Item { at, token: *token, tail: operands });
        at = at.saturating_add(length).saturating_add(1);
        rest = next;
    }
    found
}

/// コードの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 版の語がシェーダーでない (D3DXERR_INVALIDDATA)。
    NotShader,
    /// 測っていないコード。
    Unmeasured,
}

/// `D3DXFindShaderComment` の探す目印 `four` の注釈の、本体の始まりのバイトの位置とバイト数。
///
/// # 契約
/// - 拒む: 版が頂点・画素・テクスチャのシェーダーでなければ [`Refusal::NotShader`]
/// - 後: 目印の後ろに一語より多く持つ初めの注釈の、目印の次の語の位置と長さ。無ければ `None` @test(comments_with_a_body_are_found) @test(sake::guests d3dxshader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (無ければ無い)
pub fn comment(code: &[u32], four: u32) -> Result<Option<(u32, u32)>, Refusal> {
    let version = code.first().copied().ok_or(Refusal::NotShader)?;
    if !matches!(family(version), VERTEX | PIXEL | TEXTURE) {
        return Err(Refusal::NotShader);
    }
    let found = items(code).into_iter().find_map(|item| {
        let (first, body) = item.tail.split_first()?;
        (item.token & 0xFFFF == COMMENT && *first == four && !body.is_empty()).then_some((item.at, body.len()))
    });
    Ok(found.and_then(|(at, words)| {
        let offset = u32::try_from(at.checked_add(2)?.checked_mul(4)?).ok()?;
        let size = u32::try_from(words.checked_mul(4)?).ok()?;
        Some((offset, size))
    }))
}

/// レジスターの種類 (D3DSHADER_PARAM_REGISTER_TYPE) と番号。
const fn register(operand: u32) -> (u32, u32) {
    (((operand >> 28) & 7) | ((operand >> 8) & 0x18), operand & 0x7FF)
}

/// dcl の初めの語の、使い方と番号。
const fn declared(usage: u32) -> (u32, u32) {
    (usage & 0x1F, (usage >> 16) & 0xF)
}

/// 入力か出力。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// `D3DXGetShaderInputSemantics`。
    Input,
    /// `D3DXGetShaderOutputSemantics`。
    Output,
}

/// 使い方: 位置。
const POSITION: u32 = 0;
/// 使い方: 点の大きさ。
const PSIZE: u32 = 4;
/// 使い方: テクスチャ座標。
const TEXCOORD: u32 = 5;
/// 使い方: 色。
const COLOR: u32 = 10;
/// 使い方: 霧。
const FOG: u32 = 11;
/// 使い方: 深度。
const DEPTH: u32 = 12;

/// dcl の命令が `kind` の種類のレジスターを宣言する値を、並びの順に `answer` で意味にしたもの。
fn declarations(items: &[Item<'_>], kind: u32, answer: impl Fn(u32, u32) -> (u32, u32)) -> Vec<(u32, u32)> {
    items
        .iter()
        .filter_map(|item| match (item.token & 0xFFFF, item.tail) {
            (DCL, [usage, to]) if register(*to).0 == kind => Some(answer(*usage, register(*to).1)),
            _ => None,
        })
        .collect()
}

/// 宣言と定数の命令の他の引数のうち、種類 `kind` のレジスターの番号を、小さい順に一度ずつ。
fn used(items: &[Item<'_>], kind: u32) -> Vec<u32> {
    let mut numbers = Vec::new();
    for item in items {
        if matches!(item.token & 0xFFFF, COMMENT | DCL | DEF) {
            continue;
        }
        for &operand in item.tail {
            if operand & OPERAND != 0 && register(operand).0 == kind {
                numbers.push(register(operand).1);
            }
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// `numbers` のそれぞれの番号を、使い方 `usage` の番号にしたもの。
fn numbered(numbers: Vec<u32>, usage: u32) -> Vec<(u32, u32)> {
    numbers.into_iter().map(|number| (usage, number)).collect()
}

/// `D3DXGetShaderInputSemantics`・`D3DXGetShaderOutputSemantics` の書く、使い方と番号の並び。
///
/// 2.0 までの頂点シェーダーの出力は書いたレジスターから (テクスチャ座標、色、位置・霧・点の大きさの順にそれぞれ番号順)、1.x の画素
/// シェーダーの入力は使ったレジスターから (テクスチャ座標、色の順にそれぞれ番号順) 読み、他は dcl の並びの順。
///
/// # 契約
/// - 拒む: 版が頂点・画素のシェーダーでなければ [`Refusal::NotShader`]。大きい番号が 1 から 3 でないなら [`Refusal::Unmeasured`]
/// - 後: 版と向きの規則の並び @test(written_registers_are_listed_once_in_order) @test(sake::guests d3dxshader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (知らないレジスターは並びに入らない)
pub fn semantics(code: &[u32], side: Side) -> Result<Vec<(u32, u32)>, Refusal> {
    let version = code.first().copied().ok_or(Refusal::NotShader)?;
    let pixel = match family(version) {
        PIXEL => true,
        VERTEX => false,
        _ => return Err(Refusal::NotShader),
    };
    let major = major(version);
    if !(1..=3).contains(&major) {
        return Err(Refusal::Unmeasured);
    }
    let items = items(code);
    let dcl = |usage, _| declared(usage);
    Ok(match (pixel, side) {
        (false, Side::Input) => declarations(&items, 1, dcl),
        (false, Side::Output) if major == 3 => declarations(&items, 6, dcl),
        (false, Side::Output) => {
            let other = used(&items, 4).into_iter().filter_map(|number| match number {
                0 => Some((POSITION, 0)),
                1 => Some((FOG, 0)),
                2 => Some((PSIZE, 0)),
                _ => None,
            });
            let mut listed = numbered(used(&items, 6), TEXCOORD);
            listed.extend(numbered(used(&items, 5), COLOR));
            listed.extend(other);
            listed
        }
        (true, Side::Input) if major == 3 => declarations(&items, 1, dcl),
        (true, Side::Input) if major == 2 => items
            .iter()
            .filter_map(|item| match (item.token & 0xFFFF, item.tail) {
                (DCL, [_, to]) => match register(*to) {
                    (1, _) => Some((COLOR, 0)),
                    (3, number) => Some((TEXCOORD, number)),
                    _ => None,
                },
                _ => None,
            })
            .collect(),
        (true, Side::Input) => {
            let mut listed = numbered(used(&items, 3), TEXCOORD);
            listed.extend(numbered(used(&items, 1), COLOR));
            listed
        }
        (true, Side::Output) if major >= 2 => {
            let mut listed = numbered(used(&items, 8), COLOR);
            listed.extend(used(&items, 9).into_iter().map(|_| (DEPTH, 0)));
            listed
        }
        // 1.x の画素シェーダーの出力は、書くレジスターによらず色 0 の一つ。
        (true, Side::Output) => vec![(COLOR, 0)],
    })
}

/// 定数の表 `table` (`CTAB` の注釈の本体の語) の、サンプラーの定数の名前の位置 (表の先頭からのバイト)。
///
/// # 契約
/// - 拒む: 定数の情報が語の境に無いか、定数か名前が表の外なら `None`
/// - 後: レジスターの組がサンプラーの定数の名前の位置を、表の定数の順に @test(only_the_samplers_are_named) @test(sake::guests d3dxshader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表の外なら拒む)
#[must_use]
pub fn sampler_names(table: &[u32]) -> Option<Vec<u32>> {
    /// レジスターの組: サンプラー (D3DXRS_SAMPLER)。
    const SAMPLER: u32 = 3;
    /// 定数一つの情報の語の数 (20 バイト)。
    const INFO: usize = 5;
    let &[_, _, _, count, first, ..] = table else { return None };
    if !first.is_multiple_of(4) {
        return None;
    }
    let from = host_len(first.checked_div(4)?);
    let infos = table.get(from..from.checked_add(host_len(count).checked_mul(INFO)?)?)?;
    let bytes = host_len(4).checked_mul(table.len())?;
    let mut names = Vec::new();
    for &[name, set, ..] in infos.as_chunks::<INFO>().0 {
        if set & 0xFFFF == SAMPLER {
            if host_len(name) >= bytes {
                return None;
            }
            names.push(name);
        }
    }
    Some(names)
}

/// `D3DXGetShaderSamplers` の名前の、コードの先頭からのバイトの位置。
///
/// # 契約
/// - 拒む: 版が頂点・画素のシェーダーでなければ [`Refusal::NotShader`]。定数の表が壊れていれば [`Refusal::Unmeasured`]
/// - 後: 画素シェーダーの定数の表のサンプラーの名前の位置。頂点シェーダーか表が無ければ空 @test(sake::guests d3dxshader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表が無ければ空)
pub fn samplers(code: &[u32]) -> Result<Vec<u32>, Refusal> {
    let version = code.first().copied().ok_or(Refusal::NotShader)?;
    match family(version) {
        PIXEL => {}
        VERTEX => return Ok(Vec::new()),
        _ => return Err(Refusal::NotShader),
    }
    let Some((offset, size)) = comment(code, CONSTANT_TABLE)? else { return Ok(Vec::new()) };
    let from = host_len(offset.checked_div(4).ok_or(Refusal::Unmeasured)?);
    let past = from.checked_add(host_len(size.checked_div(4).ok_or(Refusal::Unmeasured)?));
    let table = past.and_then(|past| code.get(from..past));
    let names = table.and_then(sampler_names).ok_or(Refusal::Unmeasured)?;
    let mut found = Vec::new();
    for name in names {
        found.push(offset.checked_add(name).ok_or(Refusal::Unmeasured)?);
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
