//! D3D12CreateDevice: 渡されたアダプターへの問い合わせと、装置の作成。
//!
//! アダプターはゲストの書いたオブジェクトかもしれないので、身元は COM の方法を呼んで聞く。呼ぶ順は Windows と同じで
//! (guest/d3d12given.golden)、次に何を呼ぶかは、ゲストに触れない関数 [`Step::next`] が決める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::adapters::{DisplayAdapter, Luid};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, FeatureLevel};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake::win::ole32::com::guid;
use sake_save::Save;

use super::D3d12;
use super::api::E_INVALIDARG;
use super::cases::D3d12Case;
use super::device::wanted;
use super::object::{Kind, create, drop_one, hand, owner};

/// 台帳の名前。
const API: &str = "D3D12CreateDevice";
/// DXGI_ERROR_UNSUPPORTED。
const DXGI_ERROR_UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_DEVICE_RESET。
pub(super) const DXGI_ERROR_DEVICE_RESET: u32 = 0x887A_0007;
/// IID_IDXGIAdapter。
const DXGI_ADAPTER: [u8; 16] = guid(0x2411_E7E1, 0x12AC, 0x4CCF, [0xBD, 0x14, 0x97, 0x98, 0xE8, 0x53, 0x4D, 0xC0]);
/// IID_IDXCoreAdapter。
const DXCORE_ADAPTER: [u8; 16] = guid(0xF0DB_4C7F, 0xFE5A, 0x42A2, [0xBD, 0x62, 0xF2, 0xA6, 0xCF, 0x6F, 0xC8, 0x3E]);
/// 公開の見出しに無いインターフェイスの IID。DXGI のアダプターは答えない。
const PRIVATE_ADAPTER: [u8; 16] = guid(0x23FD_BE30, 0x0292, 0x491B, [0x89, 0xF2, 0xAE, 0xEC, 0xFC, 0xFA, 0x11, 0xC6]);
/// DXGI_ADAPTER_DESC のバイト数。
const DESCRIPTION_LEN: usize = 0x124;

/// 頼まれた水準の届き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// 作れる。
    Reached,
    /// 水準だが WARP の届かないもの。
    Beyond,
    /// 装置の水準でない番号。
    Unknown,
}

/// D3D_FEATURE_LEVEL の水準 `level` を最低として、装置を作れるか。
///
/// # 契約
/// - 後: 11_0・11_1・12_0・12_1 と、計算だけの 1_0_GENERIC・1_0_CORE は作れる。12_2 は届かない。他は水準でない @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_levels_are_the_six)
///
/// 篩型で絞らない: ゲストの渡す番号はどの値でも
pub(super) const fn reach(level: u32) -> Reach {
    match level {
        0xB000 | 0xB100 | 0xC000 | 0xC100 | 0x1000 | 0x100 => Reach::Reached,
        0xC200 => Reach::Beyond,
        _ => Reach::Unknown,
    }
}

/// 渡されたアダプターへの問い合わせの、今呼んでいるもの。`first` と `second` は参照を一つずつ預かっているポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Step {
    /// IDXGIAdapter の照会。
    #[save(1)]
    Adapter,
    /// IDXCoreAdapter の照会。始めの照会が断られていれば `first` は `None`。
    #[save(2)]
    Core {
        #[save(1)]
        first: Option<u32>,
    },
    /// [`PRIVATE_ADAPTER`] の照会。
    #[save(3)]
    Private {
        #[save(1)]
        first: u32,
    },
    /// 二度目の IDXGIAdapter の照会。
    #[save(4)]
    Again {
        #[save(1)]
        first: u32,
    },
    /// GetDesc。
    #[save(5)]
    Describe {
        #[save(1)]
        first: u32,
        #[save(2)]
        second: u32,
    },
    /// 二度目の照会の参照を返す。
    #[save(6)]
    DropSecond {
        #[save(1)]
        first: u32,
        #[save(2)]
        second: u32,
        #[save(3)]
        found: Option<DisplayAdapter>,
    },
    /// 始めの照会の参照を返す。
    #[save(7)]
    DropFirst {
        #[save(1)]
        first: u32,
        #[save(2)]
        found: Option<DisplayAdapter>,
    },
}

/// 呼ぶ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    /// IUnknown::QueryInterface。
    Query(&'static [u8; 16]),
    /// IUnknown::Release。
    Release,
    /// IDXGIAdapter::GetDesc。
    Describe,
}

/// 方法の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Answer {
    /// 照会が答えたポインタ。
    Pointer(u32),
    /// 説明の LUID。
    Described(Luid),
    /// 失敗の HRESULT。
    Failed,
    /// Release が戻った。
    Released,
}

/// 答えの後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// 次を呼ぶ。
    Call(Step),
    /// DXGI のアダプターではなかった。
    NotAdapter,
    /// 聞き終えた。機械に無いアダプターなら `None`。
    Found(Option<DisplayAdapter>),
    /// Windows で測っていない答え方。
    Unmeasured,
}

impl Step {
    /// 渡されたアダプター `adapter` への、呼ぶオブジェクトと方法。
    ///
    /// # 契約
    /// - 後: 照会は渡されたもの、説明と返却は照会が答えたものに頼む @test(sake::guests d3d12given::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) const fn call(self, adapter: u32) -> (u32, Method) {
        match self {
            Step::Adapter | Step::Again { .. } => (adapter, Method::Query(&DXGI_ADAPTER)),
            Step::Core { .. } => (adapter, Method::Query(&DXCORE_ADAPTER)),
            Step::Private { .. } => (adapter, Method::Query(&PRIVATE_ADAPTER)),
            Step::Describe { second, .. } => (second, Method::Describe),
            Step::DropSecond { second, .. } => (second, Method::Release),
            Step::DropFirst { first, .. } => (first, Method::Release),
        }
    }

    /// `answer` を受けた後にすること。
    ///
    /// # 契約
    /// - 後: 聞き終えたときと断ったとき、照会が答えた参照は一つずつ返してある @test(sake::guests d3d12given::the_default_host_matches_windows) @kani(d3d12_adapter_references_are_given_back)
    ///
    /// 篩型で絞らない: 答えはゲストの書いたオブジェクトのもので、どの値でも
    pub(super) fn next(self, answer: Answer) -> Next {
        match (self, answer) {
            (Step::Adapter, Answer::Pointer(first)) => Next::Call(Step::Core { first: Some(first) }),
            (Step::Adapter, Answer::Failed) => Next::Call(Step::Core { first: None }),
            (Step::Core { first: Some(first) }, Answer::Failed) => Next::Call(Step::Private { first }),
            (Step::Core { first: None }, Answer::Failed) => Next::NotAdapter,
            (Step::Private { first }, Answer::Failed) => Next::Call(Step::Again { first }),
            (Step::Again { first }, Answer::Pointer(second)) => Next::Call(Step::Describe { first, second }),
            (Step::Describe { first, second }, Answer::Described(luid)) => Next::Call(Step::DropSecond { first, second, found: DisplayAdapter::with_luid(luid) }),
            (Step::Describe { first, second }, Answer::Failed) => Next::Call(Step::DropSecond { first, second, found: None }),
            (Step::DropSecond { first, found, .. }, Answer::Released) => Next::Call(Step::DropFirst { first, found }),
            (Step::DropFirst { found, .. }, Answer::Released) => Next::Found(found),
            (Step::Adapter | Step::Core { .. } | Step::Private { .. } | Step::Again { .. } | Step::Describe { .. } | Step::DropSecond { .. } | Step::DropFirst { .. }, _) => Next::Unmeasured,
        }
    }
}

/// 装置の作成の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Request {
    /// 頼まれた最低の水準。
    #[save(1)]
    level: u32,
    /// IID の番地。
    #[save(2)]
    iid: u32,
    /// 出力先の番地。
    #[save(3)]
    out: u32,
}

/// アダプターに聞いている途中の作成。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// 渡されたアダプター。
    #[save(1)]
    adapter: u32,
    /// 頼み。
    #[save(2)]
    request: Request,
    /// 今呼んでいるもの。
    #[save(3)]
    step: Step,
}

/// D3D12CreateDevice — アダプターの装置を作るか、そのアダプターの生きている装置を返す。
///
/// # 契約
/// - 拒む: アダプターが測っていない答え方をすれば `End`。アダプター・IID を読めないか出力先に書けなければ access violation
/// - 後: 水準でない番号はアダプターに触れず E_INVALIDARG。NULL のアダプターは [`DisplayAdapter::Screen`]。他は [`Step`] の順に聞き、DXGI のアダプターでなければ E_INVALIDARG、機械に無ければ DXGI_ERROR_UNSUPPORTED、あれば [`open`] の答え @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, FeatureLevel, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d12>, (adapter, level, iid, out): (ComObject, FeatureLevel, Va, Va)) -> Result<Reply, End> {
    if reach(level.0) == Reach::Unknown {
        return refuse(ctx, out, E_INVALIDARG);
    }
    let request = Request { level: level.0, iid: iid.get(), out: out.get() };
    if adapter.0 == 0 {
        return open(ctx, DisplayAdapter::Screen, request);
    }
    ask(ctx, Opening { adapter: adapter.0, request, step: Step::Adapter })
}

/// `opening` の今の問い合わせを、アダプターに頼む。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 戻ったら [`returned`] を続ける呼び出し @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Opening) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, D3d12>, opening: Opening) -> Result<Reply, End> {
    let (object, method) = opening.step.call(opening.adapter);
    let (slot, rest) = match method {
        Method::Query(iid) => (0, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])]),
        Method::Release => (2, Vec::new()),
        Method::Describe => (8, vec![Arg::Block(vec![0; DESCRIPTION_LEN])]),
    };
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let mut args = vec![Arg::Value(object)];
    args.extend(rest);
    Ok(leaf::call(ctx, target, args, &opening))
}

/// 方法 `method` の結果 `result` と、読み戻した中身 `contents` の読み方。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていなければ内部の不変条件の違反
/// - 後: 失敗の HRESULT は [`Answer::Failed`]、照会は出力先の語、説明は終わりの LUID @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどの値でも (読むだけ)
fn answered(method: Method, result: u32, contents: &[Vec<u8>]) -> Result<Answer, End> {
    let lost = || sake::win::state("アダプターに渡した中身が戻っていない");
    let refused = result.cast_signed() < 0;
    match method {
        Method::Release => Ok(Answer::Released),
        Method::Query(_) | Method::Describe if refused => Ok(Answer::Failed),
        Method::Query(_) => contents.last().and_then(|out| out.last_chunk()).map(|out| Answer::Pointer(u32::from_le_bytes(*out))).ok_or_else(lost),
        Method::Describe => contents.last().and_then(|out| out.last_chunk()).map(|luid| Answer::Described(Luid::new(*luid))).ok_or_else(lost),
    }
}

/// アダプターの方法が `result` で戻った、`opening` の続き。
///
/// # 契約
/// - 拒む: 測っていない答え方なら `End`
/// - 後: 次の問い合わせか、[`create_device`] の答え @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Opening, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3d12>, opening: Opening, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let Opening { adapter, request, step } = opening;
    let (_, method) = step.call(adapter);
    match step.next(answered(method, result, contents)?) {
        Next::Call(step) => ask(ctx, Opening { step, ..opening }),
        Next::NotAdapter => refuse(ctx, Va::new(request.out), E_INVALIDARG),
        Next::Found(None) => refuse(ctx, Va::new(request.out), DXGI_ERROR_UNSUPPORTED),
        Next::Found(Some(found)) => open(ctx, found, request),
        Next::Unmeasured => Err(unsupported(API, D3d12Case::AdapterAnswer)),
    }
}

/// 出力先 `out` があれば NULL を書いて、失敗 `result` を返す。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 失敗の HRESULT @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, u32) -> Result<Reply, End>)]
fn fail(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, result: u32) -> Result<Reply, End> {
    if out.get() != 0
        && let Err(reply) = ctx.write_or_raise(out, &[0; 4])?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(result))
}

/// 機械のアダプターに届く前に断る。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: [`fail`] の答え。最後のエラーは、プロセスで始めての D3D12CreateDevice なら 0、他は ERROR_FILE_NOT_FOUND @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, u32) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, result: u32) -> Result<Reply, End> {
    let visited = core::mem::replace(&mut ctx.dll_mut().visited, true);
    ctx.set_last_error(if visited { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS })?;
    fail(ctx, out, result)
}

/// 機械のアダプター `adapter` の装置を、作るか返す。
///
/// # 契約
/// - 拒む: IID を読めないか出力先に書けなければ access violation
/// - 後: アダプターの生きている装置が外れていれば DXGI_ERROR_DEVICE_RESET、届かない水準は DXGI_ERROR_UNSUPPORTED で、出力先があれば NULL。NULL の出力先は IID を見ずに S_FALSE。装置が生きていれば同じ装置の参照を増やす。答えない IID は NULL と E_NOINTERFACE。最後のエラーは、このアダプターの装置が生きていれば ERROR_FILE_NOT_FOUND、他は 0 で、作った装置がすぐ消えれば [`drop_one`] のもの @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読み書きできるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, DisplayAdapter, Request) -> Result<Reply, End>)]
fn open(ctx: &mut Ctx<'_, '_, D3d12>, adapter: DisplayAdapter, request: Request) -> Result<Reply, End> {
    let (iid, out) = (Va::new(request.iid), Va::new(request.out));
    ctx.dll_mut().visited = true;
    let alive = ctx.dll().device(adapter);
    ctx.set_last_error(if alive.is_some() { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS })?;
    if let Some(first) = alive
        && owner(ctx, API, first)?.1.removed
    {
        return fail(ctx, out, DXGI_ERROR_DEVICE_RESET);
    }
    if reach(request.level) != Reach::Reached {
        return fail(ctx, out, DXGI_ERROR_UNSUPPORTED);
    }
    let wanted = match wanted(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if let Some(first) = alive {
        let (_, object) = owner(ctx, API, first)?;
        return hand(ctx, first, &object, &wanted, out);
    }
    let first = create(ctx, Kind::Device, None)?;
    *ctx.dll_mut().device_mut(adapter) = Some(first);
    let (_, object) = owner(ctx, API, first)?;
    let reply = hand(ctx, first, &object, &wanted, out)?;
    drop_one(ctx, first)?;
    Ok(reply)
}
