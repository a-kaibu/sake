//! 文字の並び (ID2D1RenderTarget::DrawGlyphRun)。
//!
//! 全て Windows 実機 (guest/d2dtext.golden と guest/d2dtextbig.golden) で測った。埋め込みビットマップで描く大きさの字は、ビットマップの点を
//! ブラシの色で塗る。輪郭で描く大きさの字は、DirectWrite の NATURAL_SYMMETRIC の濃さを ClearType の重み ([`sake_d2d1_core::cleartype`]) で
//! 下地に混ぜる。
//! 置き場所と判定は [`sake_d2d1_core::text`]。
//!
//! 書体は DirectWrite の物なので、面の方法で字のファイルの道筋と面の番号を尋ね、機械のフォントから像を読む。
//! 尋ね終えるまでの残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。

use sake_d2d1_core::places::{Bearing, Cell, Opacity, Pen, Table, in_bytes, pair_words, right_to_left};
use sake_d2d1_core::cleartype::{Counts, Mode, Order, Rendering, Shading, Strength, Weights, sampled_level};
use sake_num::{Absent, OrAbsent as _};
use sake_dwrite_core::gdi::{self, Hinting, Letter};
use sake_d2d1_core::text::{Advanced, Grid, bitmapped, designed, file_name, origins, pens, placed, runs, same_name};
use sake_font::cleartype::{Dropout, aliased, coverage, gray, toned_coverage};
use sake_font::sysface::{Face, FontFile};
use sake_geom::Point;
use sake_vector::image::Area;
use sake_vector::letters::{Letters, Stamps};
use sake_vector::ramp::Ramp;
use sake_save::Save;
use sake_vector::paint::Canvas;
use sake_vector::queue::Step as Draw;
use sake_vector::real::Real;

use super::D2d1;
use super::cases::D2d1Case;
use super::draw::{gradient_ink, inked, paint, ready};
use super::factory::reals;
use super::object::{Thing, given, thing};
use super::form::IGNORED;
use super::target::target;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::guid;
use sake::win::state;

/// 方法の名前。
const API: &str = "ID2D1RenderTarget::DrawGlyphRun";

/// IUnknown の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// Release。
const RELEASE: u32 = 2;
/// IDWriteFontFace::GetFiles。
const GET_FILES: u32 = 4;
/// IDWriteFontFace::GetIndex。
const GET_INDEX: u32 = 5;
/// IDWriteFontFace::GetSimulations。
const GET_SIMULATIONS: u32 = 6;
/// IDWriteFontFile::GetReferenceKey。
const GET_REFERENCE_KEY: u32 = 3;
/// IDWriteFontFile::GetLoader。
const GET_LOADER: u32 = 4;
/// IDWriteLocalFontFileLoader::GetFilePathFromKey。
const GET_FILE_PATH: u32 = 5;
/// 道筋を受ける場所の文字の数。
const PATH_ROOM: u32 = 260;
/// その置き場のバイト数。
const PATH_BYTES: u32 = PATH_ROOM * 2;
/// D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE (0 は既定)。
const CLEARTYPE: u32 = 1;
/// D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE。
const GRAYSCALE: u32 = 2;
/// D2D1_TEXT_ANTIALIAS_MODE_ALIASED。
const ALIASED: u32 = 3;
/// DWRITE_MEASURING_MODE の NATURAL (丸めない設計の送り幅)。
const MEASURED_NATURAL: u32 = 0;
/// DWRITE_MEASURING_MODE の GDI_NATURAL (一番大きい値)。
const NATURAL_GDI: u32 = 2;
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

/// 測っていない描き方。
fn unmeasured() -> End {
    unsupported(API, D2d1Case::UnmeasuredText)
}

/// 物 `object` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 物の表を読めなければ access violation の答え
/// - 後: 引数の先頭に物を足した方法の呼び出し @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, D2d1>, object: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(ComObject(object), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(object)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &super::Next::Text(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// 番地 `base` から並んだ `count` 個の 16 ビットの数。
///
/// # 契約
/// - 拒む: 触れられない番地があれば access violation の答え
/// - 後: 並びの順の数 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<Result<Vec<u16>, Reply>, End>)]
fn shorts(ctx: &mut Ctx<'_, '_, D2d1>, base: u32, count: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    let mut read = Vec::new();
    for at in 0..count {
        match ctx.read_or_raise::<u16>(Va::new(Table { base, stride: 2 }.at(at)))? {
            Ok(value) => read.push(value),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(read))
}

/// 番地 `base` から並んだ `count` 語。
///
/// # 契約
/// - 拒む: 触れられない番地があれば access violation の答え
/// - 後: 並びの順の語 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<Result<Vec<u32>, Reply>, End>)]
fn words(ctx: &mut Ctx<'_, '_, D2d1>, base: u32, count: u32) -> Result<Result<Vec<u32>, Reply>, End> {
    let mut read = Vec::new();
    for at in 0..count {
        match ctx.read_or_raise::<u32>(Va::new(Table { base, stride: 4 }.at(at)))? {
            Ok(value) => read.push(value),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(read))
}

/// ID2D1RenderTarget::DrawGlyphRun。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の並びかブラシ、横倒しの字、多すぎる字なら `End`
/// - 後: 描いている間でなければ何も描かずに覚える。字が無ければ何もしない。他は書体の模した形を聞く @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, Va, ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, run, brush, measuring): (ComObject, Real, Real, Va, ComObject, EnumNumber)) -> Result<Reply, End> {
    glyph_run(ctx, this.0, [x, y], run, brush.0, measuring.0)
}

/// ID2D1DeviceContext::DrawGlyphRun (字の並びの説明を受ける版)。説明は字の区切りを伝えるだけで、描き方を変えない。
///
/// # 契約
/// - 拒む: [`draw_glyph_run`] の拒むもの
/// - 後: [`draw_glyph_run`] と同じ @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, Va, Va, ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn draw_described_glyph_run(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, run, _description, brush, measuring): (ComObject, Real, Real, Va, Va, ComObject, EnumNumber)) -> Result<Reply, End> {
    glyph_run(ctx, this.0, [x, y], run, brush.0, measuring.0)
}

/// 描画先 `this` に、番地 `run` の字の並びを基線の原点 `[x, y]` から描く。
///
/// # 契約
/// - 拒む: [`draw_glyph_run`] の拒むもの
/// - 後: [`draw_glyph_run`] の後と同じ。返す値は 0 @test(sake::guests d2dlayout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Run) -> Result<Reply, End>)]
fn tuned(ctx: &mut Ctx<'_, '_, D2d1>, run: Run) -> Result<Reply, End> {
    match READS.get(run.read.len()).filter(|_| run.params != 0) {
        Some(&(slot, true)) => sake::win::leaf::call_single(ctx, ComObject(run.params), slot, &super::Next::Text(Step::Tuned(run))),
        Some(&(slot, false)) => asked(ctx, run.params, slot, Vec::new(), Step::Tuned(run)),
        None => asked(ctx, run.face, GET_SIMULATIONS, Vec::new(), Step::Simulated(run)),
    }
}

/// 書体かファイルの方法が渡した場所の `at` 番目の語。
fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or(state("DirectWrite の方法に渡した場所"))
}

/// HRESULT が失敗か。失敗した書体は測っていない。
const fn done(result: u32) -> Result<(), ()> {
    if result & 0x8000_0000 == 0 { Ok(()) } else { Err(()) }
}

/// 書体とファイルの方法が戻った後の続き。
///
/// # 契約
/// - 拒む: 方法が失敗するか、模した形の書体か、手元のファイルでない書体なら `End`
/// - 後: 次の呼び出しか、描く命令 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: 方法の答えはどの値でも
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match step {
        Step::Tuned(mut run) => {
            run.read.push(result);
            tuned(ctx, run)
        }
        Step::Simulated(run) => {
            if result != 0 {
                return Err(unmeasured());
            }
            let face = run.face;
            asked(ctx, face, GET_FILES, vec![Arg::Block(1_u32.to_le_bytes().to_vec()), Arg::Block(vec![0; 4])], Step::Filed(run))
        }
        Step::Filed(run) => {
            done(result).map_err(|()| unmeasured())?;
            let file = word(contents, 1)?;
            asked(ctx, file, GET_REFERENCE_KEY, vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])], Step::Keyed { run, file })
        }
        Step::Keyed { run, file } => {
            done(result).map_err(|()| unmeasured())?;
            let key = [word(contents, 0)?, word(contents, 1)?];
            asked(ctx, file, GET_LOADER, vec![Arg::Block(vec![0; 4])], Step::Loaded { run, file, key })
        }
        Step::Loaded { run, file, key } => {
            done(result).map_err(|()| unmeasured())?;
            let loader = word(contents, 0)?;
            let local = guid(0xB2D9_F3EC, 0xC9FE, 0x4A11, [0xA2, 0xEC, 0xD8, 0x62, 0x08, 0xF7, 0xC0, 0xA2]);
            asked(ctx, loader, QUERY_INTERFACE, vec![Arg::Block(local.to_vec()), Arg::Block(vec![0; 4])], Step::Queried { run, file, key, loader })
        }
        Step::Queried { run, file, key: [key, size], loader } => {
            done(result).map_err(|()| unmeasured())?;
            let local = word(contents, 1)?;
            let room = Arg::Block(vec![0; host_len(PATH_BYTES)]);
            asked(ctx, local, GET_FILE_PATH, vec![Arg::Value(key), Arg::Value(size), room, Arg::Value(PATH_ROOM)], Step::Pathed { run, held: vec![file, loader, local] })
        }
        Step::Pathed { run, held } => {
            done(result).map_err(|()| unmeasured())?;
            let name = contents.first().map(|bytes| file_name(bytes)).ok_or(unmeasured())?;
            released(ctx, run, held, name)
        }
        Step::Releasing { run, held, name } => released(ctx, run, held, name),
        Step::Indexed { run, name } => draw(ctx, &run, &name, host_len(result)),
    }
}

/// 尋ねるのに使った物を後ろから返し、返し終えたら面の番号を聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 次の呼び出し @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Run, Vec<u32>, Vec<u16>) -> Result<Reply, End>)]
fn released(ctx: &mut Ctx<'_, '_, D2d1>, run: Run, mut held: Vec<u32>, name: Vec<u16>) -> Result<Reply, End> {
    if let Some(object) = held.pop() {
        asked(ctx, object, RELEASE, Vec::new(), Step::Releasing { run, held, name })
    } else {
        let face = run.face;
        asked(ctx, face, GET_INDEX, Vec::new(), Step::Indexed { run, name })
    }
}

/// 描く字の書体と置き方。
struct Set<'a> {
    file: &'a FontFile,
    face: &'a Face,
    grid: Grid,
    ppem: u32,
    advanced: Vec<Advanced>,
}

/// 字の並びの書体と、字ごとの送り幅。
///
/// # 契約
/// - 拒む: 回した行列、機械に無いファイル、GDI の測り方の送り幅は `End`
/// - 後: 機械のフォントの面と字ごとの送り幅 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn set<'a>(ctx: &'a Ctx<'_, '_, D2d1>, run: &Run, canvas: &Canvas, (name, index): (&[u16], usize)) -> Result<Set<'a>, End> {
    let Ok(grid) = Grid::of(canvas.matrix) else { return Err(unmeasured()) };
    let file = ctx.under().gdi.system.iter().find(|file| file.machine.as_deref().is_some_and(|known| same_name(known, name))).ok_or(unmeasured())?;
    let face = file.faces.get(index).ok_or(unmeasured())?;
    let ppem = grid.ppem(run.em);
    // GDI の測り方 (classic と natural) は、埋め込みのビットマップのある大きさでだけ測った。
    if run.measuring > NATURAL_GDI || (run.measuring != MEASURED_NATURAL && !face.has_strike(ppem)) {
        return Err(unmeasured());
    }
    let mut advanced = Vec::new();
    for (at, &glyph) in run.glyphs.iter().enumerate() {
        let advance = if let Some(given) = &run.advances {
            given.get(at).copied()
        } else {
            let units = face.advances.get(usize::from(glyph)).or(face.advances.last());
            match run.measuring {
                MEASURED_NATURAL => units.map(|&units| designed(units, face.upm, run.em)),
                mode => units.and_then(|&units| compatible(file, face, index, (Glyph { number: glyph, units }, run.em, grid.scale), mode == NATURAL_GDI)),
            }
        };
        let [along, up] = run.offsets.as_ref().and_then(|given| given.get(at).copied()).absent(Absent::Omitted, [Real::ZERO; 2]);
        advanced.push(Advanced { advance: advance.ok_or(unmeasured())?, along, up });
    }
    Ok(Set { file, face, grid, ppem, advanced })
}

/// 送り幅を測るグリフ。
#[derive(Clone, Copy)]
struct Glyph {
    /// 番号。
    number: u16,
    /// em の単位の送り幅。
    units: u16,
}

/// GDI に合わせて測る字の送り幅 (DIP)。`scale` は一つの DIP の画素の数。
///
/// # 契約
/// - 拒む: 命令を実行しないと決まらない字なら `None`
/// - 後: 画素の格子に丸めた送り幅を DIP にした値 @test(sake::guests d2dgditext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどれでも (表を引くだけ)
fn compatible(file: &FontFile, face: &Face, index: usize, (glyph, em, scale): (Glyph, Real, Real), natural: bool) -> Option<Real> {
    let grid = gdi::Grid::new(f32::from_bits(em.bits()), f32::from_bits(scale.bits()), 1.0)?;
    let fixed_average = u16::try_from(face.average_width).ok().filter(|_| face.fixed_pitch);
    let ppem = u32::from(grid.ppem());
    // hdmx の書体の自然な測り方は、Direct2D では測っていないので断る。
    let hinting = match gdi::Hinting::of(file, face, index, gdi::Cell { glyph: glyph.number, ppem: grid.ppem() }) {
        Hinting::Instructed { classic, .. } if file.table(index, *b"hdmx").is_some() => Hinting::Instructed { classic, natural: None },
        hinting @ (Hinting::Scaled | Hinting::Instructed { .. }) => hinting,
    };
    let letter = Letter { units: glyph.units, upm: face.upm, fixed_average, hinting, strike: face.has_strike(ppem) };
    gdi::advance(letter, grid, natural).map(|pixels| Real::of(grid.dips(pixels)))
}

/// 字の像の点の長方形 (画素) の全て。
///
/// # 契約
/// - 拒む: ビットマップで描かない大きさと書体、像の無い字は `End`
/// - 後: 字ごとの置き場所に置いた像の点 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn dots(set: &Set<'_>, run: &Run) -> Result<Vec<[i32; 4]>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    if run.measuring == MEASURED_NATURAL && !bitmapped(face.behavior(ppem), face.has_strike(ppem)) {
        return Err(unmeasured());
    }
    let strikes = face.bitmaps.and_then(|at| file.strikes.get(at)).ok_or(unmeasured())?;
    let mut rects = Vec::new();
    for (&glyph, [x, y]) in run.glyphs.iter().zip(pens(grid, run.origin, run.right_to_left, advanced)) {
        let image = strikes.dots(ppem, glyph).map_err(|_| unmeasured())?;
        let corner = Pen([x, y]).corner(Bearing { left: i32::from(image.left), top: i32::from(image.top) });
        rects.extend(runs([image.width, image.height], corner, |x, y| image.lit(sake_font::strike::Dot { x, y })));
    }
    Ok(rects)
}

/// 平滑化せずに輪郭で描く字の点の長方形 (画素) の全て。原点はビットマップの字と同じ画素。
///
/// # 契約
/// - 拒む: 走査変換できない字は `End`
/// - 後: 字ごとの置き場所に置いた、輪郭の中の画素 @test(sake::guests d2dgray::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn hard(set: &Set<'_>, run: &Run) -> Result<Vec<[i32; 4]>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    let mut rects = Vec::new();
    for (&glyph, [x, y]) in run.glyphs.iter().zip(pens(grid, run.origin, run.right_to_left, advanced)) {
        let contours = file.contours(face, glyph).ok_or(unmeasured())?;
        for (column, row) in aliased(&contours, face.upm, ppem).ok_or(unmeasured())? {
            let (column, row) = (i32::try_from(column).map_err(|_| unmeasured())?, i32::try_from(row).map_err(|_| unmeasured())?);
            rects.push(Pen([x, y]).dot(Cell { column, row }));
        }
    }
    Ok(rects)
}

/// 輪郭の字の滑らかさ。
#[derive(Clone, Copy, Debug)]
enum Smoothing {
    /// 三色ごとの濃さ。中間の ClearType の強さがあれば行ごとに混ぜる。
    ClearType(Option<Strength>),
    /// 字の色 (赤・緑・青、0 から 1) を持つ、一つの濃さ。
    Gray([Real; 3]),
}

/// 輪郭で描く字の画素の位置と、赤・緑・青の濃さ (灰色は三色同じ)。字の順。
///
/// # 契約
/// - 拒む: 走査変換できない字は `End`
/// - 後: 字ごとの置き場所の画素の濃さ @test(sake::guests d2dtextbig::the_default_host_matches_windows) @test(sake::guests d2dgray::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn lit(set: &Set<'_>, run: &Run, smoothing: Smoothing) -> Result<Vec<([i64; 2], [u8; 3])>, End> {
    let &Set { file, face, grid, ppem, ref advanced } = set;
    let mut found = Vec::new();
    for (&glyph, at) in run.glyphs.iter().zip(origins(run.origin, run.right_to_left, advanced)) {
        let contours = file.contours(face, glyph).ok_or(unmeasured())?;
        let (corner, dots) = if let Smoothing::Gray(_) = smoothing {
            let (corner, [right, down]) = grid.sampled(at, [4, 4]);
            let image = gray(&contours, face.upm, ppem, sake_font::cleartype::Offset { right: i64::from(right), down: i64::from(down) }).ok_or(unmeasured())?;
            (corner, image.into_iter().map(|(at, count)| (at, [sampled_level(count); 3])).collect::<Vec<_>>())
        } else {
            let (corner, [right, down]) = grid.sample(at);
            let offset = sake_font::cleartype::Offset { right: i64::from(right), down: i64::from(down) };
            let image = match smoothing {
                Smoothing::ClearType(Some(strength)) => toned_coverage(&contours, face.upm, Dropout::Off, ppem, offset, |[red, green, blue]| strength.mix(Counts { red, green, blue })),
                Smoothing::ClearType(None) | Smoothing::Gray(_) => coverage(&contours, face.upm, Dropout::Off, ppem, offset),
            };
            let image = image.ok_or(unmeasured())?;
            (corner, image.lit())
        };
        let [column, row] = corner;
        found.extend(placed(Point { x: column, y: row }, dots).into_iter().map(|((across, down), levels)| ([across, down], levels)));
    }
    Ok(found)
}

/// 一色のブラシの、輪郭で描く字の画素。字の順に重ねる。
///
/// # 契約
/// - 拒む: [`lit`] の拒むもの
/// - 後: 切り抜きの範囲の中の、字ごとの濃さの重み @test(sake::guests d2dtextbig::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn outlined(set: &Set<'_>, run: &Run, canvas: &Canvas, (weights, order, smoothing): (&Weights, Order, Smoothing)) -> Result<Letters, End> {
    let mut letters = match smoothing {
        Smoothing::ClearType(_) => Letters::new(weights.ink()),
        // 灰色の滑らかさは、色を 8 ビットに丸めずに混ぜる。
        Smoothing::Gray(color) => Letters::unrounded(in_bytes(color)),
    };
    for (at, levels) in lit(set, run, smoothing)? {
        letters.add(canvas.area, at, weights.weigh(levels, order));
    }
    Ok(letters)
}

/// グラデーションのブラシの色 `ramp` の、輪郭で描く字の画素。字の順に重ねる。
///
/// # 契約
/// - 拒む: [`lit`] の拒むもの
/// - 後: 切り抜きの範囲の中の、画素ごとの色を字の濃さで重ねる値 @test(sake::guests d2dgradtext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
fn gradient(set: &Set<'_>, run: &Run, canvas: &Canvas, (ramp, shading): (&Ramp, Shading)) -> Result<Stamps, End> {
    let mut stamps = Stamps::default();
    let smoothing = if shading == Shading::Gray { Smoothing::Gray([Real::ZERO; 3]) } else { Smoothing::ClearType(None) };
    for (at, levels) in lit(set, run, smoothing)? {
        stamp(&mut stamps, canvas.area, (ramp, shading), (at, levels));
    }
    Ok(stamps)
}

/// 面の番号まで分かった字の並びを、描く命令にする。
///
/// # 契約
/// - 拒む: 単色でも線形グラデーションでもないブラシと、[`set`]・[`dots`]・[`outlined`]・[`gradient`] の拒むもの。輪郭で描く字は、灰色か印字の滑らかさ、透けを使う描画先も
/// - 後: 点か字の画素の全てを一度に塗る命令が、溜めた命令の終わりにある。画素が無ければ変わらない @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 並びはどれでも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, &[u16], usize) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, name: &[u16], index: usize) -> Result<Reply, End> {
    let solid = match thing(ctx.dll(), API, run.brush)?.1 {
        Thing::Solid(solid) => Some(*solid),
        Thing::Linear(_) => None,
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) | Thing::Shared(_) => return Err(unmeasured()),
    };
    let held = target(ctx.dll(), API, run.target)?;
    let canvas = held.canvas();
    let set = set(ctx, run, &canvas, (name, index))?;
    let Rendering { tuning, order, mode, strength } = Rendering::read(&run.read).ok_or(unmeasured())?;
    // GDI の測り方は、埋め込みのビットマップのある大きさでは、滑らかにせずビットマップの点を塗る。
    let outlines = run.measuring == MEASURED_NATURAL && set.face.draws_plain_outlines(set.ppem);
    // NATURAL_SYMMETRIC を埋め込みのビットマップのある大きさで描く画素は、合わせ方を測っていない。
    // ALIASED・GDI_CLASSIC・GDI_NATURAL・NATURAL の輪郭の大きさは、命令で整える形を測っていない。
    if (mode == Mode::Symmetric && !outlines) || (mode == Mode::Hinted && outlines) {
        return Err(unmeasured());
    }
    if outlines {
        // ClearType は、透けを見ない描画先の、既定か ClearType の滑らかさでだけ測った。
        if held.format.alpha != IGNORED {
            return Err(unmeasured());
        }
        let Some(solid) = solid else {
            let shading = match held.state.text {
                0..=CLEARTYPE => Shading::ClearType,
                GRAYSCALE => Shading::Gray,
                _ => return Err(unmeasured()),
            };
            // 描画の設定を持つ描画先の、グラデーションの字の画素は測っていない。
            if run.params != 0 {
                return Err(unmeasured());
            }
            let ramp = gradient_ink(ctx.dll(), API, run.brush, &canvas)?.ok_or(unmeasured())?;
            let stamps = gradient(&set, run, &canvas, (&ramp, shading))?;
            return stamped(ctx, run, stamps);
        };
        if held.state.text == ALIASED && run.params == 0 {
            let rects = hard(&set, run)?;
            return filled(ctx, run, rects);
        }
        let [red, green, blue, alpha] = solid.color;
        let smoothing = match held.state.text {
            0..=CLEARTYPE => Smoothing::ClearType(strength),
            // 灰色の滑らかさの描画の設定の値は測っていない。
            GRAYSCALE if run.params == 0 => Smoothing::Gray([red, green, blue]),
            _ => return Err(unmeasured()),
        };
        let opacity = Opacity { alpha, brush: solid.look.opacity }.both();
        let weights = match smoothing {
            Smoothing::ClearType(_) => Weights::of([red, green, blue], opacity, tuning),
            Smoothing::Gray(color) => Weights::gray(color, opacity),
        };
        let letters = outlined(&set, run, &canvas, (&weights, order, smoothing))?;
        if letters.is_empty() {
            return Ok(Reply::Return(0));
        }
        return paint(ctx, API, run.target, |_, _| Ok(Some(Draw::Letters(letters))));
    }
    let rects = dots(&set, run)?;
    let Some(_) = solid else {
        // 埋め込みのビットマップの点は、濃さ 255 の字の画素と同じ色になる (塗りの歩きとは丸めが違う)。
        let ramp = gradient_ink(ctx.dll(), API, run.brush, &canvas)?.ok_or(unmeasured())?;
        let mut stamps = Stamps::default();
        for [left, top, right, bottom] in rects {
            for y in top..bottom {
                for x in left..right {
                    stamp(&mut stamps, canvas.area, (&ramp, Shading::ClearType), ([i64::from(x), i64::from(y)], [255; 3]));
                }
            }
        }
        return stamped(ctx, run, stamps);
    };
    filled(ctx, run, rects)
}

/// 字の画素 `stamps` を一度に重ねる命令にする。
///
/// # 契約
/// - 拒む: [`paint`] の拒むもの
/// - 後: 命令が溜めた命令の終わりにある。画素が無ければ変わらない @test(sake::guests d2dgradtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 並びはどれでも (並べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, Stamps) -> Result<Reply, End>)]
fn stamped(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, stamps: Stamps) -> Result<Reply, End> {
    if stamps.is_empty() {
        return Ok(Reply::Return(0));
    }
    paint(ctx, API, run.target, |_, _| Ok(Some(Draw::Stamps(stamps))))
}

/// 画素 `at` の濃さ `levels` の字の画素を、グラデーションの色で `stamps` に足す。
///
/// # 契約
/// - 後: 画素が範囲 `area` の中なら足す @test(sake::guests d2dgradtext::the_default_host_matches_windows)
/// - 変える: stamps
///
/// 篩型で絞らない: 位置はどの値でも
fn stamp(stamps: &mut Stamps, area: Area, (ramp, shading): (&Ramp, Shading), (at, levels): ([i64; 2], [u8; 3])) {
    let [x, y] = at;
    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else { return };
    let [blue, green, red, alpha] = ramp.unrounded(Point { x, y });
    let found = shading.stamp(levels, [red, green, blue, alpha]);
    stamps.add(area, at, found);
}

/// 点の長方形 `rects` (画素) の全てを、ブラシの色で一度に塗る命令にする。
///
/// # 契約
/// - 拒む: [`paint`] の拒むもの
/// - 後: 命令が溜めた命令の終わりにある。長方形が無ければ変わらない @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: 並びはどれでも (並べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &Run, Vec<[i32; 4]>) -> Result<Reply, End>)]
fn filled(ctx: &mut Ctx<'_, '_, D2d1>, run: &Run, rects: Vec<[i32; 4]>) -> Result<Reply, End> {
    if rects.is_empty() {
        return Ok(Reply::Return(0));
    }
    let edges: Vec<[Real; 4]> = rects.into_iter().map(|rect| rect.map(Real::from_int)).collect();
    paint(ctx, API, run.target, |dll, canvas| {
        let canvas = Canvas { smooth: false, ..canvas };
        inked(dll, API, run.brush, (&canvas, canvas.stamped(&edges).map_err(D2d1Case::from)))
    })
}
