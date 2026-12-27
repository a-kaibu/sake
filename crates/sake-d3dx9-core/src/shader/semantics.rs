//! 宣言と使っているレジスタから読む、入出力の意味とサンプラー。

use super::*;

/// レジスターの種類 (D3DSHADER_PARAM_REGISTER_TYPE) と番号。
pub(super) const fn register(operand: u32) -> (u32, u32) {
    (((operand >> 28) & 7) | ((operand >> 8) & 0x18), operand & 0x7FF)
}

/// dcl の初めの語の、使い方と番号。
pub(super) const fn declared(usage: u32) -> (u32, u32) {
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
pub(super) const POSITION: u32 = 0;
/// 使い方: 点の大きさ。
pub(super) const PSIZE: u32 = 4;
/// 使い方: テクスチャ座標。
pub(super) const TEXCOORD: u32 = 5;
/// 使い方: 色。
pub(super) const COLOR: u32 = 10;
/// 使い方: 霧。
pub(super) const FOG: u32 = 11;
/// 使い方: 深度。
pub(super) const DEPTH: u32 = 12;

/// dcl の命令が `kind` の種類のレジスターを宣言する値を、並びの順に `answer` で意味にしたもの。
pub(super) fn declarations(items: &[Item<'_>], kind: u32, answer: impl Fn(u32, u32) -> (u32, u32)) -> Vec<(u32, u32)> {
    items
        .iter()
        .filter_map(|item| match (item.token & 0xFFFF, item.tail) {
            (DCL, [usage, to]) if register(*to).0 == kind => Some(answer(*usage, register(*to).1)),
            _ => None,
        })
        .collect()
}

/// 宣言と定数の命令の他の引数のうち、種類 `kind` のレジスターの番号を、小さい順に一度ずつ。
pub(super) fn used(items: &[Item<'_>], kind: u32) -> Vec<u32> {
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
pub(super) fn numbered(numbers: Vec<u32>, usage: u32) -> Vec<(u32, u32)> {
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
