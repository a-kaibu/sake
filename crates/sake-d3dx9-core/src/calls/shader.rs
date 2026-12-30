//! シェーダーのコードを読む関数。読み方は [`crate::shader`] にあり、ここはゲストのメモリを読み書きする。

use sake_core::end::Broken;
use sake_num::len32;
use sake_winapi::args::Fourcc;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::refused;
use crate::address::{Stride, dword_length};
use crate::cases::D3dx9Case;
use crate::shader::{self as read, Refusal, Side};

#[cfg(test)]
mod tests;

/// D3D_OK。
const OK: u32 = 0;
/// S_FALSE。
const FALSE: u32 = 1;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;

/// ゲストの番地 `code` のコードを、終わりの語まで読む。
///
/// # 契約
/// - 拒む: 読めない語なら access violation
/// - 後: 版の語から終わりの語までの列 @test(tests::shader_code_is_read_to_its_end)
pub(super) fn load(guest: &mut Guest<'_>, code: Va) -> Result<Vec<u32>, Halt> {
    read::gather(|at| {
        let from = Va::new(Stride { base: code.get(), step: 4 }.at(at));
        let [word] = guest.words(from)?;
        Ok(word)
    })
}

/// 個数を語にする。
fn counted(length: usize) -> Result<u32, Halt> {
    len32(length).ok_or(Halt::Broken(Broken::State("シェーダーの読んだものの数")))
}

/// D3DXGetShaderSize — コードの終わりの語までのバイト数。NULL は 0。
///
/// # 契約
/// - 拒む: 読めないコードは access violation
/// - 後: 版の語から終わりの語までのバイト数 @test(tests::shader_code_is_read_to_its_end)
pub fn shader_size(mut guest: Guest<'_>, (code,): (Va,)) -> Result<Answer, Halt> {
    if code.get() == 0 {
        return Ok(Answer::new(0));
    }
    let words = load(&mut guest, code)?;
    dword_length(words.len()).map(Answer::new).ok_or(Halt::Broken(Broken::State("コードの長さ")))
}

/// D3DXGetShaderVersion — コードの初めの語。NULL は 0。
///
/// # 契約
/// - 拒む: 読めないコードは access violation
/// - 後: 初めの語 @test(tests::shader_code_is_read_to_its_end)
pub fn shader_version(mut guest: Guest<'_>, (code,): (Va,)) -> Result<Answer, Halt> {
    if code.get() == 0 {
        return Ok(Answer::new(0));
    }
    let [word] = guest.words(code)?;
    Ok(Answer::new(word))
}

/// D3DXFindShaderComment — 目印の注釈の本体の番地とバイト数。
///
/// # 契約
/// - 拒む: 読めないコードと書けない出力先は access violation
/// - 後: NULL のコードは INVALIDCALL、シェーダーでない版は D3DXERR_INVALIDDATA、無ければ S_FALSE で、どれも出力先に 0 を書く。在れば番地と長さを書いて D3D_OK @test(tests::a_comment_is_found_by_its_mark)
/// - 失敗: 変えうる guest — 番地を書いた後で止まる
pub fn find_shader_comment(mut guest: Guest<'_>, (code, four, data, bytes): (Va, Fourcc, Va, Va)) -> Result<Answer, Halt> {
    let (result, at, length) = if code.get() == 0 {
        (INVALIDCALL, 0, 0)
    } else {
        let words = load(&mut guest, code)?;
        match read::comment(&words, four.0) {
            Ok(Some((offset, size))) => (OK, Stride { base: code.get(), step: 1 }.at(offset), size),
            Ok(None) => (FALSE, 0, 0),
            Err(Refusal::NotShader) => (INVALIDDATA, 0, 0),
            Err(Refusal::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredShader)),
        }
    };
    for (to, word) in [(data, at), (bytes, length)] {
        guest.write_optional_words(to, &[word])?;
    }
    Ok(Answer::new(result))
}

/// 意味の並びを `to` に、個数を `count` に書く。
fn semantics(mut guest: Guest<'_>, side: Side, (code, to, count): (Va, Va, Va)) -> Result<Answer, Halt> {
    // NULL のコードは個数も書かない。
    if code.get() == 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let words = load(&mut guest, code)?;
    let (result, listed) = match read::semantics(&words, side) {
        Ok(listed) => (OK, listed),
        Err(Refusal::NotShader) => (INVALIDDATA, Vec::new()),
        Err(Refusal::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredShader)),
    };
    let pairs: Vec<u32> = listed.iter().flat_map(|(usage, index)| [*usage, *index]).collect();
    if !pairs.is_empty() {
        guest.write_optional_words(to, &pairs)?;
    }
    guest.write_optional_words(count, &[counted(listed.len())?])?;
    Ok(Answer::new(result))
}

/// D3DXGetShaderInputSemantics — 入力の使い方と番号。
///
/// # 契約
/// - 拒む: 読めないコードと書けない出力先は access violation。測っていないコードなら止まる
/// - 後: [`read::semantics`] の入力の並びと個数を書いて D3D_OK。NULL のコードは何も書かず INVALIDCALL、シェーダーでない版は個数 0 で D3DXERR_INVALIDDATA @test(tests::declarations_are_listed_by_side)
/// - 失敗: 変えうる guest — 並びを書いた後で止まる
pub fn shader_input_semantics(guest: Guest<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    semantics(guest, Side::Input, args)
}

/// D3DXGetShaderOutputSemantics — 出力の使い方と番号。
///
/// # 契約
/// - 拒む: [`shader_input_semantics`] と同じ
/// - 後: [`read::semantics`] の出力の並びと個数を書いて D3D_OK。他は [`shader_input_semantics`] と同じ @test(tests::declarations_are_listed_by_side)
/// - 失敗: 変えうる guest — 並びを書いた後で止まる
pub fn shader_output_semantics(guest: Guest<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    semantics(guest, Side::Output, args)
}

/// D3DXGetShaderSamplers — 定数の表のサンプラーの名前の番地と個数。
///
/// # 契約
/// - 拒む: NULL か読めないコードと書けない出力先は access violation。壊れた定数の表なら止まる
/// - 後: コードの中の名前の番地を表の順に書き、個数を書いて D3D_OK。シェーダーでない版は個数 0 で D3DXERR_INVALIDDATA @test(tests::declarations_are_listed_by_side)
/// - 失敗: 変えうる guest — 名前の番地を書いた後で止まる
pub fn shader_samplers(mut guest: Guest<'_>, (code, names, count): (Va, Va, Va)) -> Result<Answer, Halt> {
    // NULL のコードは、実機も番地 0 を読んで止まる。
    let words = load(&mut guest, code)?;
    let (result, found) = match read::samplers(&words) {
        Ok(found) => (OK, found),
        Err(Refusal::NotShader) => (INVALIDDATA, Vec::new()),
        Err(Refusal::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredShader)),
    };
    let pointers: Vec<u32> = found.iter().map(|offset| Stride { base: code.get(), step: 1 }.at(*offset)).collect();
    if !pointers.is_empty() {
        guest.write_optional_words(names, &pointers)?;
    }
    guest.write_optional_words(count, &[counted(pointers.len())?])?;
    Ok(Answer::new(result))
}
