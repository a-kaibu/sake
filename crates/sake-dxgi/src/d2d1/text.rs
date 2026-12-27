//! 文字の並び (ID2D1RenderTarget::DrawGlyphRun)。
//!
//! 全て Windows 実機 (guest/d2dtext.golden と guest/d2dtextbig.golden) で測った。埋め込みビットマップで描く大きさの字は、ビットマップの点を
//! ブラシの色で塗る。輪郭で描く大きさの字は、DirectWrite の NATURAL_SYMMETRIC の濃さを ClearType の重み ([`sake_d2d1_core::cleartype`]) で
//! 下地に混ぜる。
//! 置き場所と判定は [`sake_d2d1_core::text`]。
//!
//! 書体は DirectWrite の物なので、面の方法で字のファイルの道筋と面の番号を尋ね、機械のフォントから像を読む。
//! 尋ね終えるまでの残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。

use sake_d2d1_core::places::{pair_words, right_to_left};
use sake_save::Save;
use sake_vector::real::Real;
use super::D2d1;
use super::draw::ready;
use super::factory::reals;
use super::object::given;
use super::target::target;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;
use self::load::{asked, shorts, unmeasured, words};

mod load;
mod raster;
mod draw;
pub(super) use load::returned;

/// 方法の名前。
pub(super) const API: &str = "ID2D1RenderTarget::DrawGlyphRun";

/// IUnknown の仮想関数の表の番号。
pub(super) const QUERY_INTERFACE: u32 = 0;

/// Release。
pub(super) const RELEASE: u32 = 2;

/// IDWriteFontFace::GetFiles。
pub(super) const GET_FILES: u32 = 4;

/// IDWriteFontFace::GetIndex。
pub(super) const GET_INDEX: u32 = 5;

/// IDWriteFontFace::GetSimulations。
const GET_SIMULATIONS: u32 = 6;

/// IDWriteFontFile::GetReferenceKey。
pub(super) const GET_REFERENCE_KEY: u32 = 3;

/// IDWriteFontFile::GetLoader。
pub(super) const GET_LOADER: u32 = 4;

/// IDWriteLocalFontFileLoader::GetFilePathFromKey。
pub(super) const GET_FILE_PATH: u32 = 5;

/// 道筋を受ける場所の文字の数。
pub(super) const PATH_ROOM: u32 = 260;

/// その置き場のバイト数。
pub(super) const PATH_BYTES: u32 = PATH_ROOM * 2;

/// D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE (0 は既定)。
pub(super) const CLEARTYPE: u32 = 1;

/// D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE。
pub(super) const GRAYSCALE: u32 = 2;

/// D2D1_TEXT_ANTIALIAS_MODE_ALIASED。
pub(super) const ALIASED: u32 = 3;

/// DWRITE_MEASURING_MODE の NATURAL (丸めない設計の送り幅)。
pub(super) const MEASURED_NATURAL: u32 = 0;

/// DWRITE_MEASURING_MODE の GDI_NATURAL (一番大きい値)。
pub(super) const NATURAL_GDI: u32 = 2;

/// 一度に描く字の数の上限 (グリフの番号の種類の数)。
const MOST_GLYPHS: u32 = 1 << 16;

/// ゲストの渡した字の並び。
#[derive(Clone, Debug, Save)]
pub struct Run {
    /// 描画先。
    #[save(1)]
    target: u32,
    /// ブラシ。
    #[save(2)]
    brush: u32,
    /// 書体の面。
    #[save(3)]
    face: u32,
    /// 基線の原点。
    #[save(4)]
    origin: [Real; 2],
    /// 字の大きさ (DIP)。
    #[save(5)]
    em: Real,
    /// グリフの番号。
    #[save(6)]
    glyphs: Vec<u16>,
    /// 渡された送り幅。
    #[save(7)]
    advances: Option<Vec<Real>>,
    /// 渡されたずらし (進む向きと上)。
    #[save(8)]
    offsets: Option<Vec<[Real; 2]>>,
    /// 右から左か。
    #[save(9)]
    right_to_left: bool,
    /// 測り方。
    #[save(10)]
    measuring: u32,
    /// 描画先の描画の設定 (無ければ 0)。
    #[save(11, absent = 0)]
    params: u32,
    /// 設定から読んだ、ガンマ・コントラスト・ClearType の強さ (単精度のビット)・画素の並び・方法。
    #[save(12, absent = Vec::new())]
    read: Vec<u32>,
}

/// 書体の方法を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Step {
    /// 模した太字と斜体を聞いた。
    #[save(1)]
    Simulated(#[save(1)] Run),
    /// 字のファイルを聞いた。
    #[save(2)]
    Filed(#[save(1)] Run),
    /// ファイルの鍵を聞いた。
    #[save(3)]
    Keyed {
        #[save(1)]
        run: Run,
        #[save(2)]
        file: u32,
    },
    /// ファイルを読む物を聞いた。
    #[save(4)]
    Loaded {
        #[save(1)]
        run: Run,
        #[save(2)]
        file: u32,
        /// 鍵の番地と長さ。
        #[save(3)]
        key: [u32; 2],
    },
    /// 手元のファイルを読む物かを尋ねた。
    #[save(5)]
    Queried {
        #[save(1)]
        run: Run,
        #[save(2)]
        file: u32,
        #[save(3)]
        key: [u32; 2],
        #[save(4)]
        loader: u32,
    },
    /// 道筋を聞いた。
    #[save(6)]
    Pathed {
        #[save(1)]
        run: Run,
        /// 返す物 (ファイル、読む物、手元のファイルを読む物)。
        #[save(2)]
        held: Vec<u32>,
    },
    /// 一つ返した。
    #[save(7)]
    Releasing {
        #[save(1)]
        run: Run,
        #[save(2)]
        held: Vec<u32>,
        /// 道筋の最後の名前。
        #[save(3)]
        name: Vec<u16>,
    },
    /// 面の番号を聞いた。
    #[save(8)]
    Indexed {
        #[save(1)]
        run: Run,
        #[save(2)]
        name: Vec<u16>,
    },
    /// 描画の設定の値を一つ読んだ。
    #[save(9)]
    Tuned(#[save(1)] Run),
}

/// ID2D1RenderTarget::DrawGlyphRun。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の並びかブラシ、横倒しの字、多すぎる字なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。字が無ければ何もしない。他は書体の模した形を聞く @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, Va, ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, run, brush, measuring): (ComObject, Real, Real, Va, ComObject, EnumNumber)) -> Result<Reply, End> {
    glyph_run(ctx, this.0, [x, y], run, brush.0, measuring.0)
}

/// ID2D1DeviceContext::DrawGlyphRun (字の並びの説明を受ける版)。説明は字の区切りを伝えるだけで、描き方を変えない。
///
/// # 契約
/// - 拒む: [`draw_glyph_run`] の拒むもの
/// - 後: [`draw_glyph_run`] と同じ @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, Va, Va, ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_described_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, run, _description, brush, measuring): (ComObject, Real, Real, Va, Va, ComObject, EnumNumber)) -> Result<Reply, End> {
    glyph_run(ctx, this.0, [x, y], run, brush.0, measuring.0)
}

/// 描画先 `this` に、番地 `run` の字の並びを基線の原点 `[x, y]` から描く。
///
/// # 契約
/// - 拒む: [`draw_glyph_run`] の拒むもの
/// - 後: [`draw_glyph_run`] の後と同じ。返す値は 0 @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, [Real; 2], Va, u32, u32) -> Result<Reply, End>)]
pub(super) fn glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, this: u32, [x, y]: [Real; 2], run: Va, brush: u32, measuring: u32) -> Result<Reply, End> {
    given(API, &[run])?;
    let [face, em, count, indices, advances, offsets, sideways, level] = match ctx.read_or_raise::<[u32; 8]>(run)? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if !ready(ctx, API, this, Some(brush))? || count == 0 {
        return Ok(Reply::Return(0));
    }
    if sideways != 0 || count > MOST_GLYPHS || face == 0 {
        return Err(unmeasured());
    }
    let glyphs = match shorts(ctx, indices, count)? {
        Ok(glyphs) => glyphs,
        Err(raised) => return Ok(raised),
    };
    let spaced = match (advances != 0).then(|| words(ctx, advances, count)).transpose()? {
        Some(Err(raised)) => return Ok(raised),
        Some(Ok(words)) => Some(words.into_iter().map(Real::from_bits).collect()),
        None => None,
    };
    let moved = match (offsets != 0).then(|| words(ctx, offsets, pair_words(count))).transpose()? {
        Some(Err(raised)) => return Ok(raised),
        Some(Ok(words)) => Some(words.as_chunks::<2>().0.iter().map(|offset| reals(*offset)).collect()),
        None => None,
    };
    let params = target(ctx.dll(), API, this)?.params;
    let run = Run { target: this, brush, face, origin: [x, y], em: Real::from_bits(em), glyphs, advances: spaced, offsets: moved, right_to_left: right_to_left(level), measuring, params, read: Vec::new() };
    tuned(ctx, run)
}

/// IDWriteRenderingParams の読む方法の番号と、float を返すか。ガンマ・コントラスト・ClearType の強さ・画素の並び・方法の順。
const READS: [(u32, bool); 5] = [(3, true), (4, true), (5, true), (6, false), (7, false)];

/// 描画の設定があれば値を一つずつ読み、読み終えたら (無ければすぐに) 書体を尋ね始める。
///
/// # 契約
/// - 拒む: 設定か書体の表を読めなければ access violation
/// - 後: 次の呼び出し @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Run) -> Result<Reply, End>)]
pub(super) fn tuned(ctx: &mut Ctx<'_, '_, D2d1>, run: Run) -> Result<Reply, End> {
    match READS.get(run.read.len()).filter(|_| run.params != 0) {
        Some(&(slot, true)) => sake::win::leaf::call_single(ctx, ComObject(run.params), slot, &super::Next::Text(Step::Tuned(run))),
        Some(&(slot, false)) => asked(ctx, run.params, slot, Vec::new(), Step::Tuned(run)),
        None => asked(ctx, run.face, GET_SIMULATIONS, Vec::new(), Step::Simulated(run)),
    }
}
