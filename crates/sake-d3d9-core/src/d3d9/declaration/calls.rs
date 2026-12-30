//! IDirect3DDevice9::CreateVertexDeclaration と IDirect3DVertexDeclaration9::GetDeclaration。
//!
//! 実機 (guest/d3d9own.golden): 宣言は渡した要素を覚え、GetDeclaration は終わりの要素を足して返す。

use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Declaration, plain_element};
use crate::common::D3D_OK;
use crate::d3d9::calling::{Calling, NewChild, Wanted, device, kind, read_words, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::form::{END, Element, element_count};
use crate::d3d9::making::{Making, Outcome};
use crate::d3d9::object::Kind;

#[cfg(test)]
mod tests;

/// 頂点の宣言の要素の限り (D3DMAXDECLLENGTH)。
const MOST_ELEMENTS: usize = 64;

/// IDirect3DDevice9::CreateVertexDeclaration。
pub struct CreateVertexDeclaration;

impl Making for CreateVertexDeclaration {
    type Args = (ComObject, Va, Va);

    /// IDirect3DDevice9::CreateVertexDeclaration。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない要素か要素の数、読めない要素なら止まる
    /// - 後: 終わりまでの要素を持つ頂点の宣言を作る頼み @test(tests::a_declaration_keeps_its_elements)
    fn run(mut state: Calling<'_>, (this, from, out): Self::Args) -> Result<Outcome, Halt> {
        device(state.objects, this.0)?;
        let mut elements = Vec::new();
        let mut at = from.get();
        loop {
            let element: Element = read_words(&mut state.guest, Va::new(at))?;
            if element == END {
                break;
            }
            if !plain_element(element) || elements.len() >= MOST_ELEMENTS {
                return Err(refused(D3d9Case::DeclarationElement));
            }
            elements.push(element);
            at = at.checked_add(8).ok_or_else(|| refused(D3d9Case::UnreadableArgs))?;
        }
        let kind = Kind::Declaration(Declaration::new(this.0, elements));
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateVertexDeclaration", device: this.0, kind: Wanted::Ready(kind) }, out))
    }
}

/// IDirect3DVertexDeclaration9::GetDeclaration。
///
/// # 契約
/// - 拒む: 頂点の宣言でないか、書けない出力先なら止まる
/// - 後: `count` に終わりを含む要素の数、`out` が NULL でなければそこに終わりまでの要素を書く @test(tests::a_declaration_keeps_its_elements)
pub fn get_declaration(state: Calling<'_>, (this, out, count): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Kind::Declaration(declaration) = kind(objects, this.0)? else {
        return Err(refused(D3d9Case::NotDeclaration));
    };
    let mut words = declaration.elements().as_flattened().to_vec();
    words.extend(END);
    let found = element_count(words.len()).ok_or(Halt::Broken(Broken::State("頂点の宣言の要素の数")))?;
    if out.get() != 0 {
        write_words(&mut guest, out, &words)?;
    }
    write_words(&mut guest, count, &[found])?;
    Ok(Answer::new(D3D_OK))
}
