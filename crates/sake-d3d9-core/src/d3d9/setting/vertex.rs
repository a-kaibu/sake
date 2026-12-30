//! 頂点の宣言の据え方と頂点の形 (SetVertexDeclaration・GetVertexDeclaration・SetFVF・GetFVF)。
//!
//! 実機 (guest/d3d9own.golden): SetFVF は同じ並びの宣言を据え、GetVertexDeclaration はその宣言を見せる参照 0 のオブジェクトから渡す。0 の
//! SetFVF は、最後に据えたのが宣言 (NULL も) なら何も変えず、他は要素の無い宣言を据える ([`Layout`])。NULL の SetVertexDeclaration は宣言も形も無くす。

use sake_core::end::Broken;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::set_value;
use crate::common::D3D_OK;
use crate::common::lives::{Cleanup, pin, retain};
use crate::common::reclaim::Reclaiming;
use crate::common::table::Table;
use crate::d3d9::calling::{Calling, device, device_mut, kind, refused, stopped, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::declaration::Declaration;
use crate::d3d9::form::{elements_of, form_of};
use crate::d3d9::object::{Kind, Private};
use crate::d3d9::state::{Key, Layout};

/// 装置 `this` に据えた頂点の並び。
fn layout(objects: &Table<Kind, Private>, this: u32) -> Result<Layout, Halt> {
    device(objects, this)?.state.layout().ok_or(Halt::Broken(Broken::State("頂点の並びでない語")))
}

/// 据える頂点の並びを `layout` にする。
fn lay(objects: &mut Table<Kind, Private>, this: u32, layout: Layout) -> Result<(u32, Cleanup<Va>), Halt> {
    let cleanup = set_value(objects, this, Key::Layout, layout.words().as_slice().into())?;
    Ok((D3D_OK, cleanup))
}

/// IDirect3DDevice9::SetVertexDeclaration の、答えと返すもの。
pub struct SetVertexDeclaration;

impl Reclaiming for SetVertexDeclaration {
    type Args = (ComObject, ComObject);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetVertexDeclaration。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、NULL でも頂点の宣言でもないものなら止まる
    /// - 後: 宣言が据わり、GetFVF の形は同じ並びの形 (無ければ 0)。NULL なら宣言も形も無い @test(super::tests::a_declaration_and_a_form_replace_each_other)
    fn run(state: Calling<'_>, (this, declaration): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let form = if declaration.0 == 0 {
            0
        } else {
            let Kind::Declaration(found) = kind(state.objects, declaration.0)? else {
                return Err(refused(D3d9Case::NotDeclaration));
            };
            form_of(found.elements())
        };
        lay(state.objects, this.0, Layout::Declared { declaration: declaration.0, form })
    }
}

/// IDirect3DDevice9::SetFVF の、答えと返すもの。
pub struct SetFvf;

impl Reclaiming for SetFvf {
    type Args = (ComObject, Flags);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetFVF。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 頂点の形が `fvf` で、据えた宣言は無くなる。0 なら、最後に据えたのが宣言 (NULL も) ならそのまま、他は要素の無い宣言。D3D_OK @test(super::tests::a_declaration_and_a_form_replace_each_other)
    fn run(state: Calling<'_>, (this, fvf): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if fvf.0 == 0 && matches!(layout(state.objects, this.0)?, Layout::Declared { .. }) {
            return Ok((D3D_OK, Cleanup::default()));
        }
        lay(state.objects, this.0, Layout::Form(fvf.0))
    }
}

/// IDirect3DDevice9::GetFVF。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 今の頂点の形 (宣言と同じ形が無ければ 0) @test(super::tests::a_declaration_and_a_form_replace_each_other)
pub fn get_fvf(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let form = layout(objects, this.0)?.form();
    write_words(&mut guest, out, &[form])?;
    Ok(Answer::new(D3D_OK))
}

/// 装置の留める、見せる参照 0 の宣言を作る頼み。答えは新しいオブジェクトの番地。
pub struct NewImplied(pub Kind);

impl Ask for NewImplied {
    type Reply = u32;
}

/// 頂点の形の宣言を渡すときの、続き。
#[derive(Clone, Copy, Debug, sake_save::Save)]
pub struct Showing {
    /// 装置。
    device: u32,
    /// 頂点の形。
    fvf: u32,
    /// 出力先。
    out: Va,
}

/// 宣言 `shown` (0 は無い) の参照を増やして `out` に書く。
fn show(state: Calling<'_>, shown: u32, out: Va) -> Result<Step<NewImplied, Showing>, Halt> {
    let Calling { objects, mut guest } = state;
    if shown != 0 {
        retain(objects, shown).map_err(stopped)?;
    }
    write_words(&mut guest, out, &[shown])?;
    Ok(Step::Done(Answer::new(D3D_OK)))
}

/// IDirect3DDevice9::GetVertexDeclaration。
pub struct GetVertexDeclaration;

impl Operation for GetVertexDeclaration {
    type Args = (ComObject, Va);
    type State<'a> = Calling<'a>;
    type Ask = NewImplied;
    type Next = Showing;

    /// IDirect3DDevice9::GetVertexDeclaration。
    ///
    /// # 契約
    /// - 拒む: 装置でない、並びを測っていない形、書けない出力先なら止まる
    /// - 後: 据えた宣言か、SetFVF の形の宣言か、どちらも無ければ NULL を書き、その参照が一つ増える。形の宣言がまだ無ければ作る頼み @test(super::tests::a_form_has_one_declaration)
    /// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
    fn start(state: Calling<'_>, (this, out): Self::Args) -> Result<Step<NewImplied, Showing>, Halt> {
        let fvf = match layout(state.objects, this.0)? {
            Layout::Unset => return show(state, 0, out),
            Layout::Declared { declaration, .. } => return show(state, declaration, out),
            Layout::Form(fvf) => fvf,
        };
        if let Some(known) = device(state.objects, this.0)?.implied.get(&fvf).copied() {
            return show(state, known, out);
        }
        let elements = elements_of(fvf).ok_or_else(|| refused(D3d9Case::VertexForm))?;
        Ok(Step::Ask(NewImplied(Kind::Declaration(Declaration::new(this.0, elements))), Showing { device: this.0, fvf, out }))
    }

    /// 作った宣言を装置に覚えさせて渡す。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、書けない出力先なら止まる
    /// - 後: 装置が留めている宣言を覚え、参照を一つ増やして渡す @test(super::tests::a_form_has_one_declaration)
    fn resume(state: Calling<'_>, Showing { device, fvf, out }: Showing, made: u32) -> Result<Step<NewImplied, Showing>, Halt> {
        pin(state.objects, made).map_err(stopped)?;
        device_mut(state.objects, device)?.implied.insert(fvf, made);
        show(state, made, out)
    }
}
