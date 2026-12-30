//! 外に何も頼まないスタックの方法。

use sake_num::guid;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{S_OK, Stacked};
use crate::calls::read_words;
use crate::stack as rules;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
pub(super) const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_ID3DXMatrixStack。
const IID_STACK: [u8; 16] = guid(0xC7885BA7_F990_4FE7_922D_8515E477DD85);

/// ID3DXMatrixStack::QueryInterface。持たない IID では出力先に何も書かない。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXMatrixStack は参照を一つ増やし、同じポインタを書いて S_OK。他は E_NOINTERFACE @test(tests::a_stack_lives_from_creation_to_release)
pub fn query_interface(mut state: Stacked<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.stacks.found(this)?;
    let wanted: [u8; 16] = state.math.guest.read(iid)?;
    if wanted != IID_IUNKNOWN && wanted != IID_STACK {
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.stacks.add(this)?;
    state.math.guest.write(out, &this.0.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// ID3DXMatrixStack::AddRef。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる。数があふれれば `Exhausted`
/// - 後: 参照を一つ増やし、増やした後の数 @test(tests::a_stack_lives_from_creation_to_release)
pub fn add_ref(state: Stacked<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.stacks.add(this).map(Answer::new)
}

/// ID3DXMatrixStack::Pop。底では何も変えない。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる
/// - 後: 段を一つ降ろして S_OK。場所は縮めない @test(tests::a_stack_lives_from_creation_to_release)
pub fn pop(state: Stacked<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (_, stack) = state.stacks.counted(this)?;
    stack.depth = stack.levels().popped().depth;
    Ok(Answer::new(S_OK))
}

/// ID3DXMatrixStack::LoadIdentity。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる。行列に書けなければ access violation
/// - 後: 今の行列を単位行列にして S_OK @test(tests::a_stack_lives_from_creation_to_release)
pub fn load_identity(mut state: Stacked<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let stack = state.stacks.found(this)?;
    state.math.guest.write(stack.entry(stack.depth)?, rules::IDENTITY.map(u32::to_le_bytes).as_flattened())?;
    Ok(Answer::new(S_OK))
}

/// ID3DXMatrixStack::LoadMatrix。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる。行列を読み書きできなければ access violation
/// - 後: 今の行列を `from` のビットのままにして S_OK @test(tests::a_stack_lives_from_creation_to_release)
pub fn load_matrix(mut state: Stacked<'_>, (this, from): (ComObject, Va)) -> Result<Answer, Halt> {
    let stack = state.stacks.found(this)?;
    let given: [u32; 16] = read_words(&mut state.math.guest, from)?;
    state.math.guest.write(stack.entry(stack.depth)?, given.map(u32::to_le_bytes).as_flattened())?;
    Ok(Answer::new(S_OK))
}

/// ID3DXMatrixStack::GetTop。
///
/// # 契約
/// - 拒む: スタックでないポインタなら止まる
/// - 後: 今の行列の番地 (16 の境) @test(tests::a_stack_lives_from_creation_to_release)
pub fn get_top(state: Stacked<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let stack = state.stacks.found(this)?;
    Ok(Answer::new(stack.entry(stack.depth)?.get()))
}
