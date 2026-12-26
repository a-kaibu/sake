//! IDirect3DSwapChain9: 裏の面の連なりと、装置に足すスワップチェーン。
//!
//! 実機 (guest/d3d9chain.golden): 装置は 0 番のスワップチェーンを見せる参照 0 で持ち、読めばいつも同じオブジェクトを返す。足した
//! スワップチェーンは装置の番号に現れず、裏の面は自分の参照を増やさない。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, Index, ValueType};
use super::adapter::DISPLAY_MODE;
use super::object::counts::{give, pin, retain};
use super::device::USAGE_RENDERTARGET;
use super::image::{Image, POOL_DEFAULT, Pixels, Shape, get_or_raise, put_or_raise, put_words};
use super::object::{Kind, Surface, new_object};
use sake_d3d9_core::d3d9::present::{Defaults, Present, refused};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// スワップチェーンの裏の面の連なり。
#[derive(Debug, Save)]
pub(super) struct Backs {
    /// 0 番の裏の面。Present が表へ出す。
    #[save(1)]
    pub(super) first: u32,
    /// Present で画素を回す連なり。裏の面が一つなら無い。
    #[save(2)]
    pub(super) flip: Option<Flip>,
}

/// 裏の面が二つ以上の連なりの、0 番の後。
#[derive(Debug, Save)]
pub(super) struct Flip {
    /// 1 番からの裏の面。
    #[save(1)]
    pub(super) later: Vec<u32>,
    /// 表に出ている面の画素。
    #[save(2)]
    pub(super) front: Pixels,
}

impl Backs {
    /// 全ての裏の面。
    ///
    /// # 契約
    /// - 後: 0 番からの番号の順の番地 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) fn all(&self) -> Vec<u32> {
        let mut found = vec![self.first];
        found.extend_from_slice(self.later());
        found
    }

    /// 1 番からの裏の面。
    ///
    /// # 契約
    /// - 後: 番号の順の番地。裏の面が一つなら空 @test(sake::guests d3d9flip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) const fn later(&self) -> &[u32] {
        match &self.flip {
            Some(flip) => flip.later.as_slice(),
            None => &[],
        }
    }
}

/// IDirect3DSwapChain9 の状態。
#[derive(Debug, Save)]
pub(super) struct Chain {
    /// 作った装置のオブジェクト。
    #[save(1)]
    pub(super) device: u32,
    /// 決めた D3DPRESENT_PARAMETERS。窓は表へ出す先。
    #[save(2)]
    pub(super) settled: Present,
    /// 裏の面のオブジェクト。
    #[save(3)]
    pub(super) backs: Backs,
}

/// 決めた設定 `settled` のスワップチェーンを、見せる参照 0 で作る。
///
/// # 契約
/// - 拒む: 描く先にできない大きさか、尽きた資源なら `End`
/// - 後: 装置 `device` の持つ、画素の全て 0 の裏の面を留めた新しいスワップチェーンの番地 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Present) -> Result<u32, End>)]
pub(super) fn build_chain(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, settled: Present) -> Result<u32, End> {
    let made = ctx.com_object(&super::vtables::IDIRECT3DSWAPCHAIN9)?;
    let backs = build_backs(ctx, device, made, settled)?;
    let kept = backs.all();
    ctx.dll_mut().adopt(made, 0, Kind::SwapChain(Chain { device, settled, backs }));
    for surface in kept {
        pin(ctx.dll_mut(), api, surface)?;
    }
    Ok(made)
}

/// 決めた設定 `settled` のスワップチェーン `chain` の、画素の全て 0 の裏の面の連なりを作る。留めは呼ぶ側が付ける。
///
/// # 契約
/// - 拒む: 描く先にできない大きさか、尽きた資源なら `End`
/// - 後: 装置 `device` の新しい裏の面 @test(sake::guests d3d9chain::the_default_host_matches_windows) @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, u32, Present) -> Result<Backs, End>)]
pub(super) fn build_backs(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, chain: u32, settled: Present) -> Result<Backs, End> {
    let shape = Shape { format: settled.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: settled.width, height: settled.height, depth: 1 };
    let back = |ctx: &mut Ctx<'_, '_, D3d9>| new_object(ctx, 0, Kind::Surface(Surface::Back { device, chain: Some(chain), image: Image::hosted(shape)? }));
    let first = back(ctx)?;
    let mut later = Vec::new();
    for _ in 1..settled.count {
        later.push(back(ctx)?);
    }
    let flip = if later.is_empty() { None } else { Some(Flip { later, front: Image::hosted(shape)?.pixels }) };
    Ok(Backs { first, flip })
}

/// IDirect3DDevice9::GetSwapChain。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 番なら装置のスワップチェーンを書いてその参照が一つ増え、他の番号は NULL を書いて INVALIDCALL。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_swap_chain(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetSwapChain";
    let chain = ctx.dll().device(API, this.0)?.chain;
    if index.0 == 0 { lend(ctx, API, chain, out.get()) } else { Ok(Reply::after(put_or_raise(ctx, out.get(), &[0])?, Reply::Return(INVALIDCALL))) }
}

/// オブジェクト `object` を `out` に書き、参照を一つ増やす。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `api` の `End`
/// - 後: 書いて D3D_OK。書けない出力先ならアクセス違反の例外で、参照は変わらない @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
/// - 順序: 書いてから参照を増やす
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn lend(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    if let Err(raised) = put_or_raise(ctx, out, &[object])? {
        return Ok(raised);
    }
    retain(ctx.dll_mut(), api, object)?;
    Ok(Reply::Return(D3D_OK))
}

/// 頼まれた設定 `asked` を、出す窓に合わせて決める。
///
/// # 契約
/// - 拒む: 出す窓が無ければ `api` の `End`
/// - 後: 出す窓 (設定の窓が 0 なら `fallback`) と、その窓のクライアント領域と今の表示モードで決めた設定。設定の窓は渡した語のまま @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 窓の番号はどの値でも (表を引くだけ)
pub(super) fn settle(ctx: &Ctx<'_, '_, D3d9>, api: &'static str, asked: Present, fallback: u32) -> Result<(u32, Present), End> {
    let window = if asked.window == 0 { fallback } else { asked.window };
    let client = super::needs::client_size(ctx, window).ok_or(unsupported(api, D3d9Case::WindowMissing))?;
    let [_, _, _, display] = DISPLAY_MODE;
    Ok((window, asked.settled(Defaults { width: client.0, height: client.1, format: display })))
}

/// IDirect3DDevice9::CreateAdditionalSwapChain。
///
/// # 契約
/// - 拒む: 装置でない、測っていない設定、無い窓、書けない出力先、尽きた資源なら `End`
/// - 後: 決めた設定 (窓は渡した語のまま) を書き戻し、参照 1 の新しいスワップチェーン。窓が 0 なら装置の窓に出す。[`refused`] の設定は NULL を書いて INVALIDCALL で、設定は変わらない。読めない設定ならアクセス違反の例外 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_additional_swap_chain(ctx: &mut Ctx<'_, '_, D3d9>, (this, present, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateAdditionalSwapChain";
    let device = ctx.dll().device(API, this.0)?.chain;
    let own = ctx.dll().chain(API, device)?.settled.window;
    let words = match get_or_raise(ctx, present.get())? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if refused(&words) {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let asked = Present::from_words(words).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    let (window, settled) = settle(ctx, API, asked, own)?;
    let made = build_chain(ctx, API, this.0, settled.onto(window))?;
    retain(ctx.dll_mut(), API, made)?;
    hand_made(ctx, API, (present, &settled), (out, made))
}

/// 決めた設定 `settled` を `present` へ書き戻し、作ったオブジェクト `made` を `out` へ書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `api` の `End`
/// - 後: 二つを書いて D3D_OK @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 設定を書いた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, (Va, &Present), (Va, u32)) -> Result<Reply, End>)]
pub(super) fn hand_made(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, (present, settled): (Va, &Present), (out, made): (Va, u32)) -> Result<Reply, End> {
    put_words(ctx, api, present.get(), &settled.words())?;
    put_words(ctx, api, out.get(), &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DSwapChain9::GetDevice。
///
/// # 契約
/// - 拒む: スワップチェーンでなければ `End`
/// - 後: 参照を増やした装置を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_chain_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain9::GetDevice";
    let device = ctx.dll().chain(API, this.0)?.device;
    lend(ctx, API, device, out.get())
}

/// IDirect3DSwapChain9::GetPresentParameters。
///
/// # 契約
/// - 拒む: スワップチェーンでなければ `End`
/// - 後: 決めた設定の十四語を書いて D3D_OK。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_present_parameters(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let words = ctx.dll().chain("IDirect3DSwapChain9::GetPresentParameters", this.0)?.settled.words();
    Ok(Reply::after(put_or_raise(ctx, out.get(), &words)?, Reply::Return(D3D_OK)))
}

/// IDirect3DSwapChain9::GetDisplayMode。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、書けない出力先なら `End`
/// - 後: `out` に今の表示モード @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_chain_display_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain9::GetDisplayMode";
    ctx.dll().chain(API, this.0)?;
    put_words(ctx, API, out.get(), &DISPLAY_MODE)?;
    Ok(Reply::Return(D3D_OK))
}

/// D3DBACKBUFFER_TYPE の最も大きい、測った値。
const MOST_KIND: u32 = 3;

/// スワップチェーン `chain` の、種類 `kind` の `index` 番の裏の面。種類は選ぶ面を変えない。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、測っていない種類なら `api` の `End`
/// - 後: 番号の裏の面。裏の面の数を超える番号なら `None` @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (測っていない種類は拒む)
fn chosen_back(d3d: &D3d9, api: &'static str, chain: u32, index: u32, kind: u32) -> Result<Option<u32>, End> {
    let back = d3d.chain(api, chain)?.backs.all().get(host_len(index)).copied();
    if kind > MOST_KIND { Err(unsupported(api, D3d9Case::BackBufferIndex)) } else { Ok(back) }
}

/// IDirect3DSwapChain9::GetBackBuffer。
///
/// # 契約
/// - 拒む: [`chosen_back`] が拒むか、書けない出力先なら `End`
/// - 後: 番号の裏の面を書いてその参照が一つ増え D3D_OK。無い番号か NULL の出力先は何も書かず INVALIDCALL @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_chain_back_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, kind, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain9::GetBackBuffer";
    match chosen_back(ctx.dll(), API, this.0, index.0, kind.0)? {
        Some(back) if out.get() != 0 => give(ctx, API, back, out.get()),
        Some(_) | None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DDevice9::GetBackBuffer — 0 番のスワップチェーンの裏の面。
///
/// # 契約
/// - 拒む: 装置でないか、[`chosen_back`] が拒めば `End`
/// - 後: 番号の裏の面を書いてその参照が一つ増え D3D_OK。無い番号なら NULL を書いて INVALIDCALL。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_back_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, index, kind, out): (ComObject, Index, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetBackBuffer";
    let own = ctx.dll().device(API, this.0)?.chain;
    let back = chosen_back(ctx.dll(), API, own, index.0, kind.0)?;
    match back {
        Some(back) if chain.0 == 0 => lend(ctx, API, back, out.get()),
        Some(_) | None => Ok(Reply::after(put_or_raise(ctx, out.get(), &[0])?, Reply::Return(INVALIDCALL))),
    }
}
