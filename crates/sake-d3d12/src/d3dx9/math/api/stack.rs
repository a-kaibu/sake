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
use sake_d3dx9_core::stack::{self as rules, ENTRY_BYTES, Levels, Side};
use sake_float::Floats;
use sake_save::Save;

use super::{guest, store};
use crate::d3dx9::cases::D3dx9Case;
use crate::d3dx9::{D3dx9, needs};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// IID_ID3DXMatrixStack。
const IID_STACK: [u8; 16] = guid(0xC788_5BA7, 0xF990, 0x4FE7, [0x92, 0x2D, 0x85, 0x15, 0xE4, 0x77, 0xDD, 0x85]);
/// 行列の並びの境。
const ALIGN: u32 = 16;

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
    ///
    /// 篩型で絞らない: 値を写すだけ
    const fn levels(self) -> Levels {
        Levels { depth: self.depth, capacity: self.capacity }
    }

    /// 段 `depth` の行列の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットで表せなければ `End`
    /// - 後: 底から `depth` 個先の行列の番地 @test(sake::guests d3dxstack::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: どの値でも (表せなければ拒む)
    fn entry(self, depth: u32) -> Result<Va, End> {
        let at = depth.checked_mul(ENTRY_BYTES).and_then(|offset| self.base.checked_add(offset));
        at.map(Va::new).ok_or(state("ID3DXMatrixStack の行列の番地"))
    }
}

/// d3dx9 のインターフェイスの全て。
pub(in crate::d3dx9) static INTERFACES: [&Interface; 1] = [&ID3DXMATRIXSTACK];

/// 仮想関数の並びは d3dx9math.h の宣言の順。
static ID3DXMATRIXSTACK: Interface = Interface {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: どの個数でも (表せなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, u32) -> Result<(u32, u32), End>)]
fn storage(ctx: &mut Ctx<'_, '_, D3dx9>, capacity: u32) -> Result<(u32, u32), End> {
    let full = End::Limit(kome::Resource::BackingBytes);
    let size = capacity.checked_mul(ENTRY_BYTES).and_then(|bytes| bytes.checked_add(ALIGN)).ok_or(full.clone())?;
    let block = ctx.heap_alloc(size)?.ok_or(full.clone())?;
    let base = block.checked_next_multiple_of(ALIGN).ok_or(full)?;
    Ok((block, base))
}

/// D3DXCreateMatrixStack。旗は使われない。
///
/// # 契約
/// - 拒む: ブロックか区画を取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: 出力先が NULL なら D3DERR_INVALIDCALL。他は単位行列一つの新しいスタックを書いて S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn found(ctx: &Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject) -> Result<Stack, End> {
    ctx.dll().stacks.counted_value(this.0).ok_or(unsupported(api, D3dx9Case::NotMatrixStack))
}

/// ID3DXMatrixStack::QueryInterface。持たない IID では出力先に何も書かない。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXMatrixStack は参照を一つ増やし、同じポインタを書いて S_OK。他は E_NOINTERFACE @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行列を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn load_matrix(ctx: &mut Ctx<'_, '_, D3dx9>, (this, from): (ComObject, Va)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::LoadMatrix", this)?;
    let given = guest!(ctx.read_or_raise::<[u8; 64]>(from));
    guest!(ctx.write_or_raise(stack.entry(stack.depth)?, &given));
    Ok(Reply::Return(S_OK))
}

/// 今の行列に、`given` が作る行列を `side` の側から掛ける。
///
/// # 契約
/// - 拒む: スタックでないポインタか、隠していない浮動小数点の例外なら `End`。行列を読み書きできなければ access violation
/// - 後: 今の行列を掛けた答えにして S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を残した後で、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D3dx9>, &str, ComObject, Side, F) -> Result<Reply, End>)]
fn apply<F: FnOnce(Floats) -> Matrix>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject, side: Side, given: F) -> Result<Reply, End> {
    let stack = found(ctx, api, this)?;
    let at = stack.entry(stack.depth)?;
    let top = guest!(ctx.read_or_raise::<[u32; 16]>(at));
    let floats = needs::floats(ctx, api)?;
    let product = rules::composed(&matrix::read(floats, top), &given(floats), side);
    guest!(store(ctx, at, matrix::flat(product)));
    Ok(Reply::Return(S_OK))
}

/// MultMatrix と MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, Va), Side) -> Result<Reply, End>)]
fn multiply_by(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, from): (ComObject, Va), side: Side) -> Result<Reply, End> {
    found(ctx, api, this)?;
    let given = guest!(ctx.read_or_raise::<[u32; 16]>(from));
    apply(ctx, api, this, side, |floats| matrix::read(floats, given))
}

/// ID3DXMatrixStack::MultMatrix。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × `from` @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn mult_matrix(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va)) -> Result<Reply, End> {
    multiply_by(ctx, "ID3DXMatrixStack::MultMatrix", args, Side::After)
}

/// ID3DXMatrixStack::MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn mult_matrix_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va)) -> Result<Reply, End> {
    multiply_by(ctx, "ID3DXMatrixStack::MultMatrixLocal", args, Side::Local)
}

/// RotateAxis と RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸 `axis` の回りの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, Va, SingleBits), Side) -> Result<Reply, End>)]
fn rotate_about(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, axis, angle): (ComObject, Va, SingleBits), side: Side) -> Result<Reply, End> {
    found(ctx, api, this)?;
    let axis = guest!(ctx.read_or_raise::<[u32; 3]>(axis));
    apply(ctx, api, this, side, |floats| rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// ID3DXMatrixStack::RotateAxis。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 軸の回りの回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, SingleBits)) -> Result<Reply, End>)]
fn rotate_axis(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va, SingleBits)) -> Result<Reply, End> {
    rotate_about(ctx, "ID3DXMatrixStack::RotateAxis", args, Side::After)
}

/// ID3DXMatrixStack::RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸の回りの回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, SingleBits)) -> Result<Reply, End>)]
fn rotate_axis_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va, SingleBits)) -> Result<Reply, End> {
    rotate_about(ctx, "ID3DXMatrixStack::RotateAxisLocal", args, Side::Local)
}

/// RotateYawPitchRoll と RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: ヨー・ピッチ・ロールの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, SingleBits, SingleBits, SingleBits), Side) -> Result<Reply, End>)]
fn turn_by(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, yaw, pitch, roll): (ComObject, SingleBits, SingleBits, SingleBits), side: Side) -> Result<Reply, End> {
    apply(ctx, api, this, side, |floats| {
        let [yaw, pitch, roll] = floats.singles([yaw.0, pitch.0, roll.0]);
        rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(yaw.copied(), pitch.copied(), roll.copied()))
    })
}

/// ID3DXMatrixStack::RotateYawPitchRoll。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn rotate_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    turn_by(ctx, "ID3DXMatrixStack::RotateYawPitchRoll", args, Side::After)
}

/// ID3DXMatrixStack::RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn rotate_yaw_pitch_roll_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    turn_by(ctx, "ID3DXMatrixStack::RotateYawPitchRollLocal", args, Side::Local)
}

/// 三つの値で作る行列 (拡大か平行移動) を掛ける。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `made` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D3dx9>, &str, (ComObject, SingleBits, SingleBits, SingleBits), Side, F) -> Result<Reply, End>)]
fn by_three<F>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, x, y, z): (ComObject, SingleBits, SingleBits, SingleBits), side: Side, made: F) -> Result<Reply, End>
where
    F: FnOnce(Floats, sake_float::Single, sake_float::Single, sake_float::Single) -> Matrix,
{
    apply(ctx, api, this, side, |floats| made(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0)))
}

/// ID3DXMatrixStack::Scale。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 拡大 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn scale(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::Scale", args, Side::After, matrix::scaling)
}

/// ID3DXMatrixStack::ScaleLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 拡大 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn scale_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::ScaleLocal", args, Side::Local, matrix::scaling)
}

/// ID3DXMatrixStack::Translate。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 平行移動 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn translate(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::Translate", args, Side::After, matrix::translation)
}

/// ID3DXMatrixStack::TranslateLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 平行移動 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
fn translate_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::TranslateLocal", args, Side::Local, matrix::translation)
}

/// ID3DXMatrixStack::GetTop。
///
/// # 契約
/// - 拒む: スタックでないポインタなら `End`
/// - 後: 今の行列の番地 (16 の境) @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn get_top(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let stack = found(ctx, "ID3DXMatrixStack::GetTop", this)?;
    Ok(Reply::Return(stack.entry(stack.depth)?.get()))
}
