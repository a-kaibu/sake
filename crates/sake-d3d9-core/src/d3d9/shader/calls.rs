//! IDirect3DDevice9::CreateVertexShader・CreatePixelShader と、作ったシェーダーの GetFunction。
//!
//! 実機 (guest/d3d9make.golden) では、作れる列は、検査 ([`crate::d3d9::validator`]) が誤りを一つも報告せずに終える列のうち、装置の持つ
//! 定数の外を読まないもの。だから作るときも検査と同じ規則に語を順に渡す。

use sake_shader::validate::Stage;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Shader, Unread, read_words};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, NewChild, Wanted, device, kind, read_words as read_at, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::making::{Making, Outcome};
use crate::d3d9::object::Kind;
use crate::d3d9::sizes::Array;

#[cfg(test)]
mod tests;

/// 番地 `from` の、種類 `stage` のシェーダーの語の列。決まりに合わなければ `None`。
///
/// # 契約
/// - 拒む: 読めないか、規則も誤りも測っていない語なら止まる
/// - 後: [`read_words`] の答え @test(tests::only_accepted_words_make_a_shader)
fn words(guest: &mut Guest<'_>, stage: Stage, from: Va) -> Result<Option<Vec<u32>>, Halt> {
    let mut at = from.get();
    let answer = read_words(stage, || {
        let [word] = read_at(guest, Va::new(at))?;
        at = at.checked_add(4).ok_or_else(|| refused(D3d9Case::UnreadableArgs))?;
        Ok::<u32, Halt>(word)
    });
    answer.map_err(|unread| match unread {
        Unread::Source(halt) => halt,
        Unread::Unmeasured => refused(D3d9Case::ShaderCode),
    })
}

/// IDirect3DDevice9::CreateVertexShader (`PIXEL` が偽) と CreatePixelShader (真)。
pub struct CreateShader<const PIXEL: bool>;

/// IDirect3DDevice9::CreateVertexShader。
pub type CreateVertexShader = CreateShader<false>;
/// IDirect3DDevice9::CreatePixelShader。
pub type CreatePixelShader = CreateShader<true>;

impl<const PIXEL: bool> Making for CreateShader<PIXEL> {
    type Args = (ComObject, Va, Va);

    /// シェーダーを作る。
    ///
    /// # 契約
    /// - 拒む: 装置でない、読めないか規則を測っていない語の列、書けない出力先なら止まる
    /// - 後: 語の列が検査の規則に合えば作る頼み。合わなければ INVALIDCALL で、ピクセルのシェーダーは NULL を書き、頂点のシェーダーは何も書かない @test(tests::only_accepted_words_make_a_shader)
    fn run(mut state: Calling<'_>, (this, function, out): Self::Args) -> Result<Outcome, Halt> {
        device(state.objects, this.0)?;
        let (api, stage) = if PIXEL { ("IDirect3DDevice9::CreatePixelShader", Stage::Pixel) } else { ("IDirect3DDevice9::CreateVertexShader", Stage::Vertex) };
        if let Some(words) = words(&mut state.guest, stage, function)? {
            let kind = Kind::Shader(Shader::new(this.0, stage, words));
            return Ok(Outcome::Make(NewChild { api, device: this.0, kind: Wanted::Ready(kind) }, out));
        }
        if PIXEL {
            write_words(&mut state.guest, out, &[0])?;
        }
        Ok(Outcome::Answer(INVALIDCALL))
    }
}

/// IDirect3DVertexShader9 と IDirect3DPixelShader9 の GetFunction。
///
/// # 契約
/// - 拒む: シェーダーでないか、書けない出力先なら止まる
/// - 後: `size` に語の全てのバイト数を書いて D3D_OK。`out` が NULL でなければ、`size` の元の値を見ずに、作ったときの語をコメントも含めて全て書く @test(tests::the_words_come_back)
pub fn get_function(state: Calling<'_>, (this, out, size): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Kind::Shader(shader) = kind(objects, this.0)? else {
        return Err(refused(D3d9Case::NotShader));
    };
    let words = shader.words();
    if out.get() != 0 {
        write_words(&mut guest, out, words)?;
    }
    let bytes = u32::try_from(words.len()).ok().and_then(|count| Array { base: 0, stride: 4 }.at(count)).ok_or_else(|| refused(D3d9Case::ShaderCode))?;
    write_words(&mut guest, size, &[bytes])?;
    Ok(Answer::new(D3D_OK))
}
