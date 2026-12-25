//! 参照機の表示モードの表と、IDirectDraw の EnumDisplayModes の列挙。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use super::Ddraw;
use super::api::{DDSD_HEIGHT, DDSD_WIDTH, DD_OK, DESC_LEN, E_INVALIDARG, device, read_word, read_words};
use super::query::{DescForm, mode_desc};

const API_MODES: &str = "IDirectDraw7::EnumDisplayModes";

/// 参照機の表示モードの表 (ddenum.golden) — 幅・高さ・深さ。全部 32 ビット。
pub(super) const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 32),
    (720, 480, 32),
    (720, 576, 32),
    (800, 600, 32),
    (1024, 768, 32),
    (1152, 864, 32),
    (1176, 664, 32),
    (1280, 720, 32),
    (1280, 768, 32),
    (1280, 800, 32),
    (1280, 960, 32),
    (1280, 1024, 32),
    (1360, 768, 32),
    (1366, 768, 32),
    (1440, 1080, 32),
    (1600, 900, 32),
    (1600, 1024, 32),
    (1600, 1200, 32),
    (1680, 1050, 32),
    (1920, 1080, 32),
    (1920, 1200, 32),
    (1920, 1440, 32),
    (2560, 1440, 32),
    (1440, 900, 32),
    (1280, 1440, 32),];

/// 参照機のどのモードも持つリフレッシュレート (ddrate.golden の旗 1 の並び)。
const RATES: [u32; 3] = [60, 100, 75];

/// 列挙がリフレッシュレートをどう渡すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    /// モードを一度ずつ渡し、レートの欄は 0。
    Unasked,
    /// モードとレートの組を全て渡す (DDEDM_REFRESHRATES)。
    Each,
}

impl Refresh {
    /// 列挙の旗の意味。DDEDM_STANDARDVGAMODES (2) は参照機の答えを変えない (ddrate.golden の旗 2 と 3)。
    ///
    /// # 契約
    /// - 拒む: DDEDM_REFRESHRATES と DDEDM_STANDARDVGAMODES の他の旗なら `None` @kani(ddraw_mode_flags)
    /// - 後: DDEDM_REFRESHRATES があれば `Each`、無ければ `Unasked` @kani(ddraw_mode_flags)
    ///
    /// 篩型で絞らない: 旗はどの値でも (照らすだけ)
    #[flux_rs::spec(fn(u32) -> Option<Refresh>)]
    pub(super) const fn of_flags(flags: u32) -> Option<Self> {
        match flags {
            0 | 2 => Some(Self::Unasked),
            1 | 3 => Some(Self::Each),
            _ => None,
        }
    }

    /// 一つのモードに渡すレートの並び。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: `Unasked` なら 0 の一つ、`Each` なら [`RATES`] @test(sake::guests ddrate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 二つの値のどちらでも (表を選ぶだけ)
    #[flux_rs::spec(fn(Refresh) -> &[u32])]
    const fn rates(self) -> &'static [u32] {
        match self {
            Self::Unasked => &[0],
            Self::Each => &RATES,
        }
    }
}

/// 列挙の全ての呼び返しに同じもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// リフレッシュレートの渡し方。
    refresh: Refresh,
    /// 絞り込む幅と高さ (絞り込まなければ `None`)。
    size: Option<(u32, u32)>,
    /// 記述の形。
    form: DescForm,
}

/// `next` 番目に渡すモードの幅・高さ・深さとレート。
///
/// # 契約
/// - 拒む: 全て渡し終えた番号なら `None`
/// - 後: モードの順に、モードごとにレートの並びの順 @test(sake::guests ddrate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize, Refresh) -> Option<((u32, u32, u32), u32)>)]
fn mode_at(next: usize, refresh: Refresh) -> Option<((u32, u32, u32), u32)> {
    let rates = refresh.rates();
    let mode = MODES.get(next.checked_div(rates.len())?)?;
    let rate = rates.get(next.checked_rem(rates.len())?)?;
    Some((*mode, *rate))
}

/// 番号 `from` から先で、幅と高さが絞り込みに合う (絞り込まなければ何でも) 最初の [`mode_at`] の番号と中身。
///
/// # 契約
/// - 拒む: 合う番号が無ければ `None` @kani(ddraw_next_mode)
/// - 後: `from` 以上で大きさの合う最も小さい番号 @test(sake::guests ddvideo::the_default_host_matches_windows) @kani(ddraw_next_mode)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Refresh, Option<(u32, u32)>, usize) -> Option<(usize, ((u32, u32, u32), u32))>)]
pub(super) fn next_mode(refresh: Refresh, size: Option<(u32, u32)>, from: usize) -> Option<(usize, ((u32, u32, u32), u32))> {
    let mut at = from;
    loop {
        let found @ ((width, height, _), _) = mode_at(at, refresh)?;
        if size.is_none_or(|size| size == (width, height)) {
            return Some((at, found));
        }
        at = at.checked_add(1)?;
    }
}

/// モードをひとつ列挙して呼び返しを呼ぶ。
///
/// # 契約
/// - 拒む: 記述を組めなければ `End`
/// - 後: 番号から先の、絞り込みに合う最初のモードの記述で、[`DescForm::frame`] の分だけ深い所の呼び返しを呼び、続きは次の番号。無ければ DD_OK @test(sake::guests ddvideo::the_default_host_matches_windows) @test(sake::guests ddenum::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize, Listing, u32, u32) -> Result<Reply, End>)]
fn call_mode(next: usize, listing: Listing, target: u32, context: u32) -> Result<Reply, End> {
    let Some((at, (mode, rate))) = next_mode(listing.refresh, listing.size, next) else {
        return Ok(Reply::Return(DD_OK));
    };
    // 記述は GetDisplayMode と同じ配置 (ddcaps.golden で測定) — 大きさ・flags・縦横と画素の形式。レートがあれば旗は同じまま欄だけが入る。
    let desc = mode_desc(mode, rate, listing.form)?;
    let args = vec![Arg::Frame(listing.form.frame()), Arg::Block(desc), Arg::Value(context)];
    Ok(Reply::Call(Callback { target, args, then: Then::DDrawEnumModes { target, context, next: at.wrapping_add(1), listing } }))
}

/// 絞り込みの記述 `desc` (0 なら無し) の幅と高さ。
///
/// # 契約
/// - 拒む: DDSD_WIDTH | DDSD_HEIGHT か 0 でない旗、読めない記述なら `End`
/// - 後: 記述が無いか旗が 0 なら絞り込まない `Ok(None)` (旗の無い幅と高さの欄は見ない)、旗が幅と高さならその大きさ、DDSURFACEDESC2 でない大きさの欄なら `Err` (E_INVALIDARG) @test(sake::guests ddvideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<Result<Option<(u32, u32)>, Reply>, End>)]
fn mode_filter(ctx: &mut Ctx<'_, '_, Ddraw>, desc: u32) -> Result<Result<Option<(u32, u32)>, Reply>, End> {
    if desc == 0 {
        return Ok(Ok(None));
    }
    if read_word(ctx, API_MODES, desc)? != DESC_LEN {
        return Ok(Err(Reply::Return(E_INVALIDARG)));
    }
    let [_, flags, height, width] = read_words(ctx, API_MODES, desc)?;
    match flags {
        0 => Ok(Ok(None)),
        flags if flags == DDSD_WIDTH | DDSD_HEIGHT => Ok(Ok(Some((width, height)))),
        _other => Err(unsupported(API_MODES, DdrawCase::EnumFlagsOrFilter)),
    }
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、旗と絞り込みの記述の両方のある列挙、[`mode_filter`] か [`enum_modes_as`] の拒むものなら `End`
/// - 後: 実機どおり参照機のモード (記述が幅と高さで絞り込めば合うものだけ) を小さい順に全部呼び返す。旗 1 ならモードごとにリフレッシュレートの順。呼び返しが NULL か記述の大きさが DDSURFACEDESC2 でなければ E_INVALIDARG。
///   実機は呼び返しが 0 を返しても止めない (ddenum.golden の edm-stop-n) @test(sake::guests ddenum::the_default_host_matches_windows) @test(sake::guests ddrate::the_default_host_matches_windows) @test(sake::guests ddvideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_display_modes(ctx: &mut Ctx<'_, '_, Ddraw>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let (this, flags, desc, context, target) = args;
    if flags != 0 || desc == 0 || target == 0 {
        return enum_modes_as(ctx, args, DescForm::Second);
    }
    device(ctx.dll(), API_MODES, this)?;
    match mode_filter(ctx, desc)? {
        Ok(size) => call_mode(0, Listing { refresh: Refresh::Unasked, size, form: DescForm::Second }, target, context),
        Err(reply) => Ok(reply),
    }
}

/// IDirectDraw4 の EnumDisplayModes。記述の形は DDSURFACEDESC2 で、絞り込みの記述は Windows で測っていない。
///
/// # 契約
/// - 拒む: [`enum_modes_as`] の拒むもの
/// - 後: DDSURFACEDESC2 の記述での [`enum_modes_as`] @test(sake::guests ddrate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_modes_second(ctx: &Ctx<'_, '_, Ddraw>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    enum_modes_as(ctx, args, DescForm::Second)
}

/// 記述の形 `form` での EnumDisplayModes。
///
/// # 契約
/// - 拒む: DirectDraw 本体でないか、絞り込みの記述か [`Refresh::of_flags`] の知らない旗があれば `End`
/// - 後: [`enum_display_modes`] と同じ列挙を `form` の記述で渡す @test(sake::guests ddrate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, (u32, u32, u32, u32, u32), DescForm) -> Result<Reply, End>)]
pub(super) fn enum_modes_as(ctx: &Ctx<'_, '_, Ddraw>, (this, flags, desc, context, target): (u32, u32, u32, u32, u32), form: DescForm) -> Result<Reply, End> {
    device(ctx.dll(), API_MODES, this)?;
    if target == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match Refresh::of_flags(flags) {
        Some(refresh) if desc == 0 => call_mode(0, Listing { refresh, form, size: None }, target, context),
        Some(_) | None => Err(unsupported(API_MODES, DdrawCase::EnumFlagsOrFilter)),
    }
}

/// 呼び返しが戻った後。実機は結果に関わらず最後まで列挙する。
///
/// # 契約
/// - 拒む: [`call_mode`] の失敗
/// - 後: 結果に関わらず次の合うモードを呼び、無ければ DD_OK @test(sake::guests ddenum::the_default_host_matches_windows) @test(sake::guests ddvideo::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests ddenum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, usize, Listing, u32) -> Result<Reply, End>)]
pub fn enum_modes_returned(target: u32, context: u32, next: usize, listing: Listing, _result: u32) -> Result<Reply, End> {
    call_mode(next, listing, target, context)
}
