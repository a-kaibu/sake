//! WIC の絵の源から作るビットマップ (ID2D1RenderTarget::CreateBitmapFromWicBitmap)。
//!
//! 全て Windows 実機 (guest/d2dwic.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。
//! - 記述の点の数の誤りは源を呼ぶ前に、形式の誤りは GetPixelFormat の後に答える。源の解像度は尋ねない。
//! - GetPixelFormat の後、参照を二つ増やし、インターフェイスを二つ尋ねて参照を返し、IWICBitmap ともう一つを尋ねてから、大きさを聞く。
//! - 源が IWICBitmap を答えれば CopyPixels を呼ばず、Lock した画素を写す (GetDataPointer、GetStride、IWICBitmap の Release、ロックの Release の順)。

use sake_num::{Absent, OrAbsent as _};
use sake_d2d1_core::Refused;
use sake_d2d1_core::wic::{self as calls, Source};
use super::cases::D2d1Case;
use sake::win::api::unsupported;
use sake_save::Save;
use sake_vector::form::Format;
use sake_vector::image::Image;
use sake_vector::real::Real;
use super::D2d1;
use super::factory::{DPI, reals, refused};
use super::object::given;
use super::target::target;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::guid;

mod steps;
pub(super) use steps::{returned};

/// 方法の名前。
pub(super) const API: &str = "ID2D1RenderTarget::CreateBitmapFromWicBitmap";

/// IUnknown と IWICBitmapSource の仮想関数の表の番号。
pub(super) const QUERY_INTERFACE: u32 = 0;

/// AddRef。
pub(super) const ADD_REF: u32 = 1;

/// Release。
pub(super) const RELEASE: u32 = 2;

/// GetSize。
pub(super) const GET_SIZE: u32 = 3;

/// GetPixelFormat。
const GET_PIXEL_FORMAT: u32 = 4;

/// CopyPixels。
pub(super) const COPY_PIXELS: u32 = 7;

/// IWICBitmap::Lock。
pub(super) const LOCK: u32 = 8;

/// IWICBitmapLock::GetStride。
pub(super) const GET_STRIDE: u32 = 4;

/// IWICBitmapLock::GetDataPointer。
pub(super) const GET_DATA_POINTER: u32 = 5;

/// Lock の読むための旗 (WICBitmapLockRead)。
pub(super) const LOCK_READ: u32 = 2;

/// [`PROBES`] の IWICBitmap を尋ねる番号。
pub(super) const BITMAP_PROBE: u32 = 6;

/// 形式を聞いてから大きさを聞くまでの呼び出し。
#[derive(Clone, Copy)]
pub(super) enum Probe {
    Add,
    Query([u8; 16]),
    Release,
}

/// 実機の順の呼び出し。尋ねるインターフェイスは実機の尋ねた IID (三つ目が IWICBitmap)。
pub(super) const PROBES: [Probe; 8] = [
    Probe::Add,
    Probe::Add,
    Probe::Query(guid(0xFA5B7BEF_AE88_47BD_BAB5_F0534C431601)),
    Probe::Query(guid(0x449494BC_B468_4927_96D7_BA90D31AB505)),
    Probe::Release,
    Probe::Release,
    Probe::Query(guid(0x00000121_A8F2_4877_BA0A_FD2B6645FB94)),
    Probe::Query(guid(0x3D4C0C61_18A4_41E4_BD80_481A4FC9F464)),
];

/// 作っている途中のビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Job {
    /// 描画先。
    pub(super) target: u32,
    /// 源。
    pub(super) source: u32,
    /// 出力先。
    pub(super) out: u32,
    /// 記述の形式と透けの扱い。
    pub(super) asked: [u32; 2],
    /// 一インチの点の数。
    pub(super) dots: [Real; 2],
    /// 装置の文脈で作るなら D2D1_BITMAP_OPTIONS。
    pub(super) options: Option<u32>,
}

/// 源の形式から決まった、作るビットマップ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Made {
    /// 源の形式。
    pub(super) kind: Source,
    /// ビットマップの形式。
    pub(super) format: Format,
}

/// ロックした源。
#[derive(Clone, Copy, Debug, Save)]
pub struct Lent {
    /// 作るもの。
    pub(super) job: Job,
    /// 源の形式。
    pub(super) made: Made,
    /// 大きさ。
    pub(super) pixels: [u32; 2],
    /// 源の答えた IWICBitmap。
    pub(super) bitmap: u32,
    /// ロック。
    pub(super) lock: u32,
}

/// ロックを返し終えた後にすること。
#[derive(Clone, Debug, Save)]
pub enum Finish {
    /// この失敗を答える。
    Fail(u32),
    /// 写した画素でビットマップを作る。
    Build(Image),
}

/// 源を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// 形式を聞いた。
    Format(Job),
    /// [`PROBES`] の `at` 番目を呼んだ。
    Probed {
        job: Job,
        made: Made,
        at: u32,
        /// 源の答えた IWICBitmap (答えなければ 0)。
        bitmap: u32,
    },
    /// 大きさを聞いた。
    Sized {
        job: Job,
        made: Made,
        bitmap: u32,
    },
    /// 画素を写した。
    Copied {
        job: Job,
        made: Made,
        /// 大きさ。
        pixels: [u32; 2],
        /// 一行のバイト数。
        stride: u32,
        /// 写し先のブロック。
        block: u32,
    },
    /// Lock を呼んだ。
    Locked(Lent),
    /// 画素の番地を聞いた。
    Pointed(Lent),
    /// 行の幅を聞いた。
    Strided {
        lent: Lent,
        /// 画素の番地。
        data: u32,
    },
    /// IWICBitmap を返した。
    Dropped {
        job: Job,
        /// ロック (取れなかったら 0)。
        lock: u32,
        then: Finish,
    },
    /// ロックを返した。
    Unlocked {
        job: Job,
        then: Finish,
    },
}

/// 源 `source` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation の答え
/// - 後: 引数の先頭に源を足した方法の呼び出し @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
pub(super) fn asked(ctx: &mut Ctx<'_, '_, D2d1>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(sake::win::args::ComObject(source), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(source)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Wic(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::CreateBitmapFromWicBitmap。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 点の数の誤りは NULL を書いた E_INVALIDARG。他は源の形式を聞く @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記述を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_from_wic(ctx: &mut Ctx<'_, '_, D2d1>, (this, source, properties, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let dots_of_target = target(ctx.dll(), API, this.0)?.dots;
    given(API, &[out])?;
    let [format, alpha, across, down] = if properties.get() == 0 {
        [0; 4]
    } else {
        match ctx.read_or_raise::<[u32; 4]>(properties)? {
            Ok(words) => words,
            Err(raised) => return Ok(raised),
        }
    };
    let described = (properties.get() != 0).then_some([across, down]);
    let job = Job { target: this.0, source: source.get(), out: out.get(), asked: [format, alpha], dots: dots_of_target, options: None };
    ask_format(ctx, API, job, described)
}

/// 点の数を決めて、源の形式を聞く。`job.dots` は描画先の点の数、`described` は記述の点の数で、記述が無ければ `None`。
///
/// # 契約
/// - 後: 記述が無ければ 96、点の数がどちらも 0 の記述は描画先の点の数。誤った点の数は NULL を書いた E_INVALIDARG @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源を呼ぶ
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Job, Option<[u32; 2]>) -> Result<Reply, End>)]
fn ask_format(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, job: Job, described: Option<[u32; 2]>) -> Result<Reply, End> {
    let default = if described.is_none() { [DPI; 2] } else { job.dots };
    let across_down = described.absent(Absent::Omitted, [0; 2]);
    let Some(dots) = sake_vector::form::dots(reals(across_down), default) else {
        return refused(ctx, api, Va::new(job.out), Refused::Argument);
    };
    asked(ctx, job.source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(Job { dots, ..job }))
}

/// ID2D1DeviceContext::CreateBitmapFromWicBitmap (1.1)。記述は形式、透け、点の数、選択肢、色の文脈の六語。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の出力先か、測っていない選択肢か色の文脈なら `End`
/// - 後: 作れない選択肢か点の数の誤りは NULL を書いた E_INVALIDARG。他は源の形式を聞き、作ったビットマップは選択肢を持つ @test(sake::guests d2dwic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記述を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_in_context(ctx: &mut Ctx<'_, '_, D2d1>, (this, source, properties, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::CreateBitmapFromWicBitmap";
    let dots_of_target = target(ctx.dll(), API, this.0)?.dots;
    given(API, &[out])?;
    let [format, alpha, across, down, options, colors] = if properties.get() == 0 {
        [0; 6]
    } else {
        match ctx.read_or_raise::<[u32; 6]>(properties)? {
            Ok(words) => words,
            Err(raised) => return Ok(raised),
        }
    };
    match calls::options(calls::Asked { options, colors }) {
        calls::Options::Made => {}
        calls::Options::Invalid => return refused(ctx, API, out, Refused::Argument),
        calls::Options::Unmeasured => return Err(unsupported(API, D2d1Case::UnmeasuredOptions)),
    }
    let described = (properties.get() != 0).then_some([across, down]);
    let job = Job { target: this.0, source: source.get(), out: out.get(), asked: [format, alpha], dots: dots_of_target, options: Some(options) };
    ask_format(ctx, API, job, described)
}
