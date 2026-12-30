//! 装置とスワップチェーンの、状態を読んで返す方法。
//!
//! 実機 (guest/d3d9chain.golden): 装置は 0 番のスワップチェーンを見せる参照 0 で持ち、読めばいつも同じオブジェクトを返す。足した
//! スワップチェーンは装置の番号に現れず、裏の面は自分の参照を増やさない。

use sake_num::host_len;
use sake_winapi::args::{Bool32, ComObject, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calling::{Calling, device, kind, raise_words, refused, stopped, write_words};
use super::cases::D3d9Case;
use super::chain::Chain;
use super::image::TARGETS;
use super::object::{Kind, Private};
use super::reset::cooperative_level;
use crate::common::lives::retain;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL, NOTFOUND};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

/// D3DBACKBUFFER_TYPE の最も大きい、測った値。
const MOST_KIND: u32 = 3;

/// スワップチェーン `this`。
///
/// # 契約
/// - 拒む: スワップチェーンでなければ止まる
/// - 後: スワップチェーンの状態 @test(tests::only_the_asked_kind_answers)
pub(super) fn chain(objects: &Table<Kind, Private>, this: u32) -> Result<&Chain, Halt> {
    let Kind::SwapChain(chain) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotSwapChain));
    };
    Ok(chain)
}

/// オブジェクト `object` を `out` に書き、参照を一つ増やす。書けない出力先ならアクセス違反の例外で、参照は変わらない。
fn lend(state: Calling<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    raise_words(&mut guest, out, &[object])?;
    retain(objects, object).map_err(stopped)?;
    Ok(Answer::new(D3D_OK))
}

/// オブジェクト `object` の参照を一つ増やして `out` に書く。書けない出力先なら参照を増やした後で止まる。
fn give(state: Calling<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    retain(objects, object).map_err(stopped)?;
    write_words(&mut guest, out, &[object])?;
    Ok(Answer::new(D3D_OK))
}

/// NULL を `out` に書いて INVALIDCALL。書けない出力先ならアクセス違反の例外。
fn absent(state: Calling<'_>, out: Va) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    raise_words(&mut guest, out, &[0])?;
    Ok(Answer::new(INVALIDCALL))
}

/// スワップチェーン `this` の、種類 `kind` の `index` 番の裏の面。種類は選ぶ面を変えない。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、測っていない種類なら止まる
/// - 後: 番号の裏の面。裏の面の数を超える番号なら `None` @test(tests::back_buffers_are_numbered)
fn chosen_back(objects: &Table<Kind, Private>, this: u32, index: Index, wanted: ValueType) -> Result<Option<u32>, Halt> {
    let back = chain(objects, this)?.backs.all().get(host_len(index.0)).copied();
    if wanted.0 > MOST_KIND { Err(refused(D3d9Case::BackBufferIndex)) } else { Ok(back) }
}

/// IDirect3DDevice9::GetSwapChain。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 0 番なら装置のスワップチェーンを書いてその参照が一つ増え、他の番号は NULL を書いて INVALIDCALL。書けない出力先ならアクセス違反の例外 @test(tests::the_first_swap_chain_is_lent)
pub fn get_swap_chain(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let own = device(state.objects, this.0)?.chain;
    if index.0 == 0 { lend(state, own, out) } else { absent(state, out) }
}

/// IDirect3DSwapChain9::GetDevice。
///
/// # 契約
/// - 拒む: スワップチェーンでなければ止まる
/// - 後: 参照を増やした装置を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(tests::the_first_swap_chain_is_lent)
pub fn get_chain_device(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let owner = chain(state.objects, this.0)?.device;
    lend(state, owner, out)
}

/// IDirect3DSwapChain9::GetPresentParameters。
///
/// # 契約
/// - 拒む: スワップチェーンでなければ止まる
/// - 後: 決めた設定の十四語を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(tests::only_the_asked_kind_answers)
pub fn get_present_parameters(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = chain(state.objects, this.0)?.settled.words();
    let mut guest = state.guest;
    raise_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DSwapChain9::GetBackBuffer。
///
/// # 契約
/// - 拒む: [`chosen_back`] が拒むか、書けない出力先なら止まる
/// - 後: 番号の裏の面を書いてその参照が一つ増え D3D_OK。無い番号か NULL の出力先は何も書かず INVALIDCALL @test(tests::back_buffers_are_numbered)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_chain_back_buffer(state: Calling<'_>, (this, index, wanted, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    match chosen_back(state.objects, this.0, index, wanted)? {
        Some(back) if out.get() != 0 => give(state, back, out),
        Some(_) | None => Ok(Answer::new(INVALIDCALL)),
    }
}

/// IDirect3DDevice9::GetBackBuffer — 0 番のスワップチェーンの裏の面。
///
/// # 契約
/// - 拒む: 装置でないか、[`chosen_back`] が拒めば止まる
/// - 後: 番号の裏の面を書いてその参照が一つ増え D3D_OK。無い番号なら NULL を書いて INVALIDCALL。書けない出力先ならアクセス違反の例外 @test(tests::back_buffers_are_numbered)
pub fn get_back_buffer(state: Calling<'_>, (this, swap, index, wanted, out): (ComObject, Index, Index, ValueType, Va)) -> Result<Answer, Halt> {
    let own = device(state.objects, this.0)?.chain;
    match chosen_back(state.objects, own, index, wanted)? {
        Some(back) if swap.0 == 0 => lend(state, back, out),
        Some(_) | None => absent(state, out),
    }
}

/// IDirect3DDevice9::GetDirect3D。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 作った IDirect3D9 を書き、その参照が一つ増える @test(tests::the_device_tells_how_it_was_made)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_direct3d(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let factory = device(state.objects, this.0)?.factory;
    give(state, factory, out)
}

/// IDirect3DDevice9::GetRenderTarget。
///
/// 実機 (guest/d3d9init.golden) は描く先の後に深度の面を並べて持ち、4 番は深度の面を返す。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら止まる
/// - 後: 0 番なら描く先、4 番なら深度の面を書いてその参照が一つ増え、1 番から 3 番までは NULL を書いて NOTFOUND @test(tests::render_targets_are_numbered)
/// - 失敗: 変えうる objects — 参照を増やした後で書けずに止まる
pub fn get_render_target(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let device = device(state.objects, this.0)?;
    match (index.0, device.depth) {
        (0, _) => {
            let target = device.target;
            give(state, target, out)
        }
        (TARGETS, Some(depth)) => give(state, depth, out),
        (1..TARGETS, _) => {
            let mut guest = state.guest;
            write_words(&mut guest, out, &[0])?;
            Ok(Answer::new(NOTFOUND))
        }
        (TARGETS.., _) => Err(refused(D3d9Case::TargetIndex)),
    }
}

/// IDirect3DDevice9::GetCreationParameters。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: `out` に CreateDevice のアダプター・装置の種類・窓・振る舞いの旗 @test(tests::the_device_tells_how_it_was_made)
pub fn get_creation_parameters(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let creation = device(state.objects, this.0)?.creation;
    let mut guest = state.guest;
    write_words(&mut guest, out, &creation)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetNumberOfSwapChains — 装置と共に作った一つ。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 1 @test(tests::the_device_tells_how_it_was_made)
pub fn get_number_of_swap_chains(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    device(state.objects, this.0)?;
    Ok(Answer::new(1))
}

/// IDirect3DDevice9::ShowCursor — 印の絵を決めていない装置の印は、いつも隠れている。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 前に見えていたかの 0 @test(tests::the_device_tells_how_it_was_made)
pub fn show_cursor(state: Calling<'_>, (this, _show): (ComObject, Bool32)) -> Result<Answer, Halt> {
    device(state.objects, this.0)?;
    Ok(Answer::new(0))
}

/// 場面の中 (`scene`) か外での SetDialogBoxMode の答え。裏の面の形式・表への出し方・Lock できる旗には依らない。
///
/// # 契約
/// - 後: 場面の中なら INVALIDCALL、外なら D3D_OK @kani(d3d9_dialog_answers) @test(tests::the_device_tells_how_it_was_made)
#[must_use]
#[flux_rs::spec(fn(bool) -> u32{v: v == 0 || v == 0x8876086C})]
pub const fn dialog_answer(scene: bool) -> u32 {
    if scene { INVALIDCALL } else { D3D_OK }
}

/// IDirect3DDevice9::SetDialogBoxMode — 窓の装置の画面には GDI のダイアログがいつも出るので、答えだけが変わる。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: [`dialog_answer`] の答え。最後のエラーは変わらない @test(tests::the_device_tells_how_it_was_made)
pub fn set_dialog_box_mode(state: Calling<'_>, (this, _enable): (ComObject, Bool32)) -> Result<Answer, Halt> {
    Ok(Answer::new(dialog_answer(device(state.objects, this.0)?.state.scene)))
}

/// IDirect3DDevice9::TestCooperativeLevel。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: [`cooperative_level`] の答え @test(tests::the_device_tells_how_it_was_made)
pub fn test_cooperative_level(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(cooperative_level(device(state.objects, this.0)?.lost)))
}
