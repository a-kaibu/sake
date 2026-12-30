//! IUnknown の方法。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused};
use crate::interfaces::iids::{PIXEL_SNAPPING, TEXT_RENDERER};
use crate::interfaces::{Class, Face, UNKNOWN, Wanted, wanted};

#[cfg(test)]
mod tests;

/// IUnknown の方法の借りる状態。
pub struct Counting<'a> {
    /// 参照の数を持つ物。
    pub objects: &'a mut dyn References,
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないか、数があふれる
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake_d2d1_core::unknown::tests::each_call_counts_one) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// # Errors
///
/// [`References::add_ref`] の断り。
pub fn add_ref(counting: Counting<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    counting.objects.add_ref(this.0).map(Answer::new)
}

/// S_OK。
const S_OK: u32 = 0;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 物の種類とポインタ。
pub trait Faces: References {
    /// 番地 `at` の物の種類。
    fn class(&self, at: u32) -> Option<Class>;
    /// 番地 `at` の物の、もう作った `face` のポインタ。
    fn face(&self, at: u32, face: Face) -> Option<u32>;
}

/// 照会の借りる状態。
pub struct Querying<'a> {
    /// 物。
    pub objects: &'a mut dyn Faces,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 物 `this` に面 `face` のポインタを足す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Showing {
    /// 物のポインタ。
    pub this: u32,
    /// 物の種類。
    pub class: Class,
    /// 足す面。
    pub face: Face,
}

impl Ask for Showing {
    type Reply = u32;
}

/// 照会に答えるポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// 答えないインターフェイス。
    Refused,
    /// もうあるポインタ。
    Known(u32),
    /// まだ無いので作るポインタ。
    Missing(Showing),
}

/// 物 `this` の、IID `iid` に答えるポインタ。
///
/// # 契約
/// - 拒む: 物でないか、測っていない IID
/// - 後: 答えないか、もうあるポインタか、作るポインタ @test(sake_d2d1_core::unknown::tests::an_interface_is_found_or_made)
///
/// # Errors
///
/// 上の拒む場合。
pub fn asked(objects: &dyn Faces, this: u32, iid: [u8; 16]) -> Result<Found, Halt> {
    let class = objects.class(this).ok_or_else(|| refused(D2d1Case::NotObject))?;
    Ok(match wanted(class, iid).map_err(|what| refused(D2d1Case::from(what)))? {
        Wanted::Refused => Found::Refused,
        Wanted::Face(face) => match objects.face(this, face) {
            Some(address) => Found::Known(address),
            None => Found::Missing(Showing { this, class, face }),
        },
    })
}

/// 照会の引数の IID。
fn iid(guest: &mut Guest<'_>, from: Va, out: Va) -> Result<[u8; 16], Halt> {
    given(&[from, out])?;
    guest.read::<16>(from)
}

type Queried = Result<Step<Showing, WordOut>, Halt>;

/// 参照を一つ増やしたポインタ `address` を書いて S_OK。
fn answering(querying: &mut Querying<'_>, out: WordOut, address: u32) -> Queried {
    querying.objects.add_ref(address)?;
    querying.guest.write(out.at(), &out.encoded(address))?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IUnknown::QueryInterface。
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = Querying<'a>;
    type Ask = Showing;
    type Next = WordOut;

    /// # 契約
    /// - 拒む: Direct2D のオブジェクトでないか、NULL の IID か出力先か、測っていない IID
    /// - 後: 答える IID なら、ポインタを書き、参照を一つ増やして S_OK。答えない IID は出力先を変えずに E_NOINTERFACE @test(sake_d2d1_core::unknown::tests::an_interface_is_found_or_made) @test(sake::guests d2dfact::the_default_host_matches_windows)
    fn start(mut querying: Querying<'_>, (this, from, out): Self::Args) -> Queried {
        let iid = iid(&mut querying.guest, from, out.at())?;
        match asked(querying.objects, this.0, iid)? {
            Found::Refused => Ok(Step::Done(Answer::new(E_NOINTERFACE))),
            Found::Known(address) => answering(&mut querying, out, address),
            Found::Missing(showing) => Ok(Step::Ask(showing, out)),
        }
    }

    fn resume(mut querying: Querying<'_>, next: WordOut, address: u32) -> Queried {
        answering(&mut querying, next, address)
    }
}

/// IDWriteTextRenderer::QueryInterface。
///
/// # 契約
/// - 拒む: 描き手でないか、NULL の IID か出力先
/// - 後: IUnknown・IDWritePixelSnapping・IDWriteTextRenderer には自分と S_OK、他は NULL と E_NOINTERFACE @test(sake_d2d1_core::unknown::tests::the_text_renderer_answers_three) @test(sake::guests d2dlayout::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、読み書きできないメモリ。
pub fn query_renderer(mut querying: Querying<'_>, (this, from, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    if querying.objects.class(this.0) != Some(Class::Renderer) {
        return Err(refused(D2d1Case::NotObject));
    }
    let iid = u128::from_le_bytes(iid(&mut querying.guest, from, out)?);
    let answered = [UNKNOWN, PIXEL_SNAPPING, TEXT_RENDERER].contains(&iid);
    let (address, code) = if answered { (this.0, S_OK) } else { (0, E_NOINTERFACE) };
    if answered {
        querying.objects.add_ref(address)?;
    }
    put(&mut querying.guest, out, &[address])?;
    Ok(Answer::new(code))
}
