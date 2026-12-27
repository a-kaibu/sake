//! ID3DXMatrixStack。行列はプロセスのヒープのブロックに置き (ゲストは GetTop の番地を読み書きする)、段と容量と掛ける向きの規則は
//! [`sake_d3dx9_core::stack`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Flags, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake::win::state;
use sake_d3dx9_core::matrix::{self, Matrix};
use sake_d3dx9_core::rotation;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::stack::{self as rules, ENTRY_BYTES, Levels, Side};
use sake_float::Floats;
use sake_save::Save;

use super::{guest, store};
use crate::d3dx9::cases::D3dx9Case;
use crate::d3dx9::{D3dx9, needs};

mod transforms;

use transforms::*;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// IID_ID3DXMatrixStack。
const IID_STACK: [u8; 16] = guid(0xC7885BA7_F990_4FE7_922D_8515E477DD85);
/// 一つのスタック。
#[derive(Clone, Copy, Debug, Save)]
pub(in crate::d3dx9) struct Stack {
    /// ヒープから取ったブロック。
    #[save(1)]
    block: u32,
    /// ブロックの中の、底の行列の番地 (16 の境)。
    #[save(2)]
    base: u32,
    /// 今の段。
    #[save(3)]
    depth: u32,
    /// 入る行列の個数。
    #[save(4)]
    capacity: u32,
}

impl Stack {
    /// 段と容量。
    ///
    /// # 契約
    /// - 後: 覚えている段と容量 @test(sake::guests d3dxstack::the_default_host_matches_windows)
    const fn levels(self) -> Levels {
        Levels { depth: self.depth, capacity: self.capacity }
    }

    /// 段 `depth` の行列の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットで表せなければ `End`
    /// - 後: 底から `depth` 個先の行列の番地 @test(sake::guests d3dxstack::the_default_host_matches_windows)
    fn entry(self, depth: u32) -> Result<Va, End> {
        let at = Stride { base: self.base, step: ENTRY_BYTES }.checked(depth);
        at.map(Va::new).ok_or(state("ID3DXMatrixStack の行列の番地"))
    }
}

/// 仮想関数の並びは d3dx9math.h の宣言の順。
pub(in crate::d3dx9) static ID3DXMATRIXSTACK: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXMatrixStack",
    slots: &[
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::QueryInterface", query_interface)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::AddRef", add_ref)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Release", release)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Pop", pop)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Push", push)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::LoadIdentity", load_identity)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::LoadMatrix", load_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::MultMatrix", mult_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::MultMatrixLocal", mult_matrix_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateAxis", rotate_axis)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateAxisLocal", rotate_axis_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateYawPitchRoll", rotate_yaw_pitch_roll)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateYawPitchRollLocal", rotate_yaw_pitch_roll_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Scale", scale)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::ScaleLocal", scale_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Translate", translate)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::TranslateLocal", translate_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::GetTop", get_top)),
    ],
};

/// 実装している d3dx9 の関数。
pub(in crate::d3dx9) static APIS: [Api; 1] = [api!(D3dx9, "D3DXCreateMatrixStack", create)];

/// `capacity` 個の行列が入るブロックと、その中の 16 の境の番地。
///
/// # 契約
/// - 拒む: 大きさが表せないか取れなければ `Limit`
/// - 後: ブロックと、16 の境の番地から `capacity` 個の行列が入る @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(u32, u32), End>)]
fn storage(ctx: &mut Ctx<'_, '_, D3dx9>, capacity: u32) -> Result<(u32, u32), End> {
    let full = End::Limit(kome::Resource::BackingBytes);
    let size = rules::block_bytes(capacity).ok_or(full.clone())?;
    let block = ctx.heap_alloc(size)?.ok_or(full.clone())?;
    let base = rules::aligned(block).ok_or(full)?;
    Ok((block, base))
}

/// D3DXCreateMatrixStack。旗は使われない。
///
/// # 契約
/// - 拒む: ブロックか区画を取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: 出力先が NULL なら D3DERR_INVALIDCALL。他は単位行列一つの新しいスタックを書いて S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Flags, Va)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3dx9>, (_flags, out): (Flags, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let levels = Levels::default();
    let (block, base) = storage(ctx, levels.capacity)?;
    guest!(ctx.write_or_raise(Va::new(base), rules::IDENTITY.map(u32::to_le_bytes).as_flattened()));
    let addr = ctx.com_object(&ID3DXMATRIXSTACK)?;
    ctx.dll_mut().stacks.counted_insert(addr, Stack { block, base, depth: levels.depth, capacity: levels.capacity });
    guest!(ctx.write_or_raise(out, &addr.to_le_bytes()));
    Ok(Reply::Return(S_OK))
}

/// `this` のスタック。
///
/// # 契約
/// - 拒む: ID3DXMatrixStack でないポインタなら `End`
/// - 後: 覚えているスタック @test(sake::guests d3dxstack::the_default_host_matches_windows)
fn found(ctx: &Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject) -> Result<Stack, End> {
    ctx.dll().stacks.counted_value(this.0).ok_or(unsupported(api, D3dx9Case::NotMatrixStack))
}

/// ID3DXMatrixStack::QueryInterface。持たない IID では出力先に何も書かない。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXMatrixStack は参照を一つ増やし、同じポインタを書いて S_OK。他は E_NOINTERFACE @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, D3dx9>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    found(ctx, "ID3DXMatrixStack::QueryInterface", this)?;
    let wanted = guest!(ctx.read_or_raise::<[u8; 16]>(iid));
    if wanted != IID_IUNKNOWN && wanted != IID_STACK {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    ctx.dll_mut().stacks.counted_add(this.0)?;
    guest!(ctx.write_or_raise(out, &this.0.to_le_bytes()));
    Ok(Reply::Return(S_OK))
}

/// ID3DXMatrixStack::AddRef。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    found(ctx, "ID3DXMatrixStack::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().stacks.counted_add(this.0)?))
}

/// ID3DXMatrixStack::Release。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら行列のブロックと区画を空ける @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    found(ctx, "ID3DXMatrixStack::Release", this)?;
    let (left, last) = ctx.dll_mut().stacks.counted_release(this.0)?;
    if let Some(stack) = last {
        ctx.heap_return(stack.block, "ID3DXMatrixStack の行列のブロック")?;
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(left))
}

/// ID3DXMatrixStack::Pop。底では何も変えない。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`
/// - 後: 段を一つ降ろして S_OK。場所は縮めない @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn pop(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::Pop", this)?;
    let levels = stack.levels().popped();
    ctx.dll_mut().stacks.counted_put(this.0, Stack { depth: levels.depth, ..stack })?;
    Ok(Reply::Return(S_OK))
}

/// ID3DXMatrixStack::Push。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。容量を増やすブロックを取れなければ `Limit`。行列に触れられなければ access violation
/// - 後: 今の行列を写した段を一つ積んで S_OK。段が容量に届けば倍の場所へ移す @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn push(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::Push", this)?;
    let levels = stack.levels().pushed().ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let mut grown = Stack { depth: levels.depth, capacity: levels.capacity, ..stack };
    if grown.capacity != stack.capacity {
        (grown.block, grown.base) = storage(ctx, grown.capacity)?;
        for depth in 0..=stack.depth {
            let entry = guest!(ctx.read_or_raise::<[u8; 64]>(stack.entry(depth)?));
            guest!(ctx.write_or_raise(grown.entry(depth)?, &entry));
        }
        ctx.heap_return(stack.block, "ID3DXMatrixStack の行列のブロック")?;
    }
    let top = guest!(ctx.read_or_raise::<[u8; 64]>(grown.entry(stack.depth)?));
    guest!(ctx.write_or_raise(grown.entry(grown.depth)?, &top));
    ctx.dll_mut().stacks.counted_put(this.0, grown)?;
    Ok(Reply::Return(S_OK))
}

/// ID3DXMatrixStack::LoadIdentity。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。行列に書けなければ access violation
/// - 後: 今の行列を単位行列にして S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn load_identity(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::LoadIdentity", this)?;
    guest!(ctx.write_or_raise(stack.entry(stack.depth)?, rules::IDENTITY.map(u32::to_le_bytes).as_flattened()));
    Ok(Reply::Return(S_OK))
}

/// ID3DXMatrixStack::LoadMatrix。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。行列を読み書きできなければ access violation
/// - 後: 今の行列を `from` のビットのままにして S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn load_matrix(ctx: &mut Ctx<'_, '_, D3dx9>, (this, from): (ComObject, Va)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::LoadMatrix", this)?;
    let given = guest!(ctx.read_or_raise::<[u8; 64]>(from));
    guest!(ctx.write_or_raise(stack.entry(stack.depth)?, &given));
    Ok(Reply::Return(S_OK))
}

/// ID3DXMatrixStack::GetTop。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`
/// - 後: 今の行列の番地 (16 の境) @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn get_top(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::GetTop", this)?;
    Ok(Reply::Return(stack.entry(stack.depth)?.get()))
}
