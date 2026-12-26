//! 文字のレイアウトの寸法: まとまりを行に分け、行を箱の中に置く (IDWriteTextLayout::GetMetrics・GetLineMetrics・GetClusterMetrics)。
//!
//! 決まりは Windows 実機 (guest/dwlines.golden・dwspacing.golden・dwjustcl.golden) で測った:
//! - 折り返しの方法が WRAP でも、切り詰める性質があれば単語を割らない。最後の行を折り返さない性質なら、高さの下の端に掛かる行だけ単語を割らない。
//! - 切り詰める性質があれば、箱より広い行は箱に入るまとまりまでに切れる (印の無いとき)。
//! - 両端揃えは、折り返して続く行を箱の幅まで広げ、箱より広い行を縮める。まとまりの幅も変わる。

use sake_num::{Absent, OrAbsent as _};
use super::api::E_INVALIDARG;
use super::Dwrite;
use super::api::works;
use super::cases::DwriteCase;
use super::first::Work;
use super::format::{Choice, Trimming};
use sake_dwrite_core::grains::{Grain, grains};
use sake_dwrite_core::ink::is_bare;
use super::layout::justify::{Edges, Seat, justified, stretch_of};
use sake_dwrite_core::levels::{depth, turned};
use sake_dwrite_core::place::{Across, Pitch, Rise, Row, bounds, left_of, rows, spaced, top_of};
use super::layout::state::Layout;
use sake_dwrite_core::wrap::{Cluster, Line, Role, Wrapping, lines};
use super::measuring::{Asked, answer};
use super::drawing::painted_layout;
use super::textlayout::layout_at;
use super::text::{given, measured};
use super::typeset::{Piece, pieces, text_points};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_dwrite_core::trim::{CutAt, Kept, Trim, Unit, cut, inked};

/// 読む向きと行の進む向きの食い違い (DWRITE_E_FLOWDIRECTIONCONFLICTS)。
const FLOW_CONFLICTS: u32 = 0x8898_500B;

/// 入れ物の足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
const E_NOT_SUFFICIENT_BUFFER: u32 = 0x8007_007A;

/// 置いた一つの行。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    /// 文字の数え方と、元の幅。
    pub(super) line: Line,
    /// 縦の寸法。
    pub(super) row: Row,
    /// 横の寸法。
    pub(super) across: Across,
    /// 切り詰めたか。
    pub(super) trimmed: bool,
    /// 描くまとまり。
    pub(super) kept: Kept,
    /// 切り詰めの印 (印の無い行は `None`)。
    pub(super) sign: Option<Piece>,
}

/// 置いたレイアウト。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Composed {
    /// 文字のまとまり。幅は行の中で占める幅。
    pub(super) pieces: Vec<Piece>,
    /// 行。
    pub(super) lines: Vec<Placed>,
    /// 行の並びの上の端。
    pub(super) top: f32,
    /// 右から読むときの、まとまりごとの、右から並ぶか (左から読むなら空)。
    pub(super) turned: Vec<bool>,
}

/// 番号 `value` (DWRITE_WORD_WRAPPING) の折り返しの方法。`trimming` は切り詰める性質があるか。
///
/// # 契約
/// - 後: 切り詰めるなら WRAP は単語を割らない @kani(dwrite_layout_wrapping) @test(sake::guests dwjustcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号の範囲は [`super::format::Choices::set`] が据えるときに確かめる
pub(super) const fn wrapping_of(value: u32, trimming: bool) -> Wrapping {
    match value {
        0 if trimming => Wrapping::Whole,
        1 => Wrapping::Never,
        3 => Wrapping::Whole,
        4 => Wrapping::Character,
        _ => Wrapping::Word,
    }
}

/// まとまりの並び `pieces` の書体の寸法。空の並びなら `empty`。
///
/// # 契約
/// - 後: 上がりと下がりの、それぞれの最も大きいもの @test(sake::guests dwspacing::the_default_host_matches_windows)
fn tallest(pieces: &[Piece], empty: Rise) -> Rise {
    let Some((first, rest)) = pieces.split_first() else { return empty };
    rest.iter().fold(first.rise, |rise, piece| rise.with(piece.rise))
}

/// 切り詰めで見る、行 `pieces` のまとまり。
fn units(pieces: &[Piece]) -> Vec<Unit> {
    pieces.iter().map(|piece| Unit { cluster: piece.cluster, point: piece.point }).collect()
}

/// 据えた切り方 `trimming` (単位は 1 か 2: 0 の行は切らない)。
const fn trim_of(trimming: Trimming) -> Trim {
    let grain = if trimming.granularity == 1 { CutAt::Character } else { CutAt::Word };
    Trim { grain, delimiter: trimming.delimiter, count: trimming.count }
}

/// ANSI コードページ `page` の機械で、行 `pieces` の後ろの空白を除くまとまりを、箱の幅 `side` に揃えて広げるか縮める。
///
/// # 契約
/// - 拒む: 広がり方の決まりに合わない文字なら `End`
/// - 後: 最後のタブより後ろのまとまりの縁へ余りを分けた幅。分ける縁を返す @test(sake::guests dwjustcl::the_default_host_matches_windows)
/// - 変える: pieces
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&str, CodePage, &mut [Piece], f32) -> Result<(), End>)]
fn stretched(api: &'static str, page: CodePage, pieces: &mut [Piece], slack: f32) -> Result<(), End> {
    let end = inked(pieces.iter().map(|piece| &piece.cluster));
    let first = pieces.iter().take(end).rposition(|piece| piece.cluster.role == Role::Tab).map(|tab| tab.saturating_add(1)).absent(Absent::NotFound, 0);
    let Some(row) = pieces.get_mut(first..end) else { return Ok(()) };
    let mut seats = Vec::with_capacity(row.len());
    for piece in row.iter() {
        let stretch = stretch_of(page, piece.point).ok_or(unsupported(api, DwriteCase::StrangeStretch))?;
        seats.push(Seat { stretch, size: piece.size });
    }
    for (piece, Edges { before, after }) in row.iter_mut().zip(justified(&seats, slack)) {
        piece.cluster.width += before + after;
        piece.shift += before;
    }
    Ok(())
}

/// レイアウト `layout` の行の寸法を求める。
///
/// # 契約
/// - 拒む: [`pieces`] の `End`。縦書き・字の余白を除く揃え・[`turned`] の知らない右から読む文字・両端揃えの切り詰めなら `End`
/// - 後: 向きが食い違えば DWRITE_E_FLOWDIRECTIONCONFLICTS、合わせる画素の比が 0 以下なら E_INVALIDARG。他は行と、行の中のまとまり @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 失敗の答えは一つの値だけ (決まった語を返すだけ)
pub(super) fn composed(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, layout: &Layout) -> Result<Result<Composed, u32>, End> {
    let choices = &layout.format.choices;
    let (reading, flow) = (choices.get(Choice::Reading), choices.get(Choice::Flow));
    if conflicts(layout) {
        return Ok(Err(FLOW_CONFLICTS));
    }
    if layout.compatible.is_some_and(|compatible| compatible.scale <= 0.0) {
        return Ok(Err(E_INVALIDARG));
    }
    let backward = reading == 1;
    let points = text_points(&layout.text);
    let strange = if reading >= 2 {
        Some(DwriteCase::VerticalLayout)
    } else if choices.get(Choice::Optical) != 0 {
        Some(DwriteCase::OpticalLayout)
    } else if points.iter().any(|point| is_backward(*point)) {
        Some(DwriteCase::BackwardText)
    } else {
        None
    };
    if let Some(strange) = strange {
        return Err(unsupported(api, strange));
    }
    if is_analysed(layout) {
        works(ctx, Work::Shaping)?;
    }
    let (pieces, empty) = pieces(ctx, api, layout)?;
    let ends = if flow == 1 { [1, 0, 2] } else { [0, 1, 2] };
    let frame = Frame {
        sides: layout.sides.map(f32::from_bits),
        tab: f32::from_bits(layout.format.tab),
        spacing: layout.format.spacing.pitch(),
        wrapping: wrapping_of(choices.get(Choice::Wrapping), layout.format.trimming.granularity != 0),
        trimming: layout.format.trimming,
        sign: Sign::of(layout)?,
        strict: choices.get(Choice::LastLine) == 0,
        alignment: choices.get(Choice::Text),
        backward,
        page: ctx.core().code_page,
    };
    let mut composed = placed(api, frame, pieces, empty)?;
    let [_, side] = frame.sides;
    let paragraph = ends.get(host_len(choices.get(Choice::Paragraph))).copied().absent_default(Absent::PastEnd);
    composed.top = top_of(composed.height(), side, paragraph);
    if backward {
        let clusters: Vec<(u32, Role)> = composed.pieces.iter().map(|piece| (piece.point, piece.cluster.role)).collect();
        composed.turned = turned(&clusters, &composed.counts()).ok_or(unsupported(api, DwriteCase::BackwardText))?;
    }
    Ok(Ok(composed))
}

/// DWRITE_TEXT_ALIGNMENT_JUSTIFIED。
pub(super) const JUSTIFIED: u32 = 3;

/// 文字と字を一対一に置く近道を使えないレイアウトか: 字を描かない文字、二つ以上の単位で一まとまりの文字、字の間隔、両端揃え、右から読む向きの
/// どれかがある。Windows 実機では、プロセスで初めてこうしたレイアウトを置くときに最後のエラーが 0 になる (guest/dwfirstdraw.golden)。
///
/// # 契約
/// - 後: 上のどれかがあれば真 @test(sake::guests dwfirstdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: レイアウトはどの値でも (比べるだけ)
fn is_analysed(layout: &Layout) -> bool {
    let simple = |grain: &Grain| grain.length == 1 && !grain.points.iter().any(|point| is_bare(*point));
    layout.format.choices.get(Choice::Text) == JUSTIFIED || layout.format.choices.get(Choice::Reading) == 1 || layout.styles.all().iter().any(|span| span.value.gaps != [0.0; 3]) || !grains(&layout.text, &[]).iter().all(simple)
}

/// 切り詰めの印のオブジェクトと幅。
#[derive(Clone, Copy, Debug)]
struct Sign {
    /// ゲストのオブジェクト。
    object: u32,
    /// 幅。
    width: f32,
    /// 基線。
    baseline: f32,
}

impl Sign {
    /// レイアウト `layout` の、測った印。印が無ければ `None`。
    fn of(layout: &Layout) -> Result<Option<Sign>, End> {
        let object = layout.format.sign;
        if object == 0 || layout.format.trimming.granularity == 0 {
            return Ok(None);
        }
        let [width, _, baseline, _] = layout.measured.as_ref().and_then(|measured| measured.sign).ok_or(state("測っていない切り詰めの印"))?;
        Ok(Some(Sign { object, width: f32::from_bits(width), baseline: f32::from_bits(baseline) }))
    }

    /// 行のまとまり `like` の書体と寸法を借りた、印のまとまり。
    const fn piece(self, like: &Piece) -> Piece {
        let cluster = Cluster { width: self.width, length: 0, role: Role::Plain, wraps: false, forced: false };
        Piece { cluster, rise: Rise { ascent: self.baseline, descent: like.rise.descent }, size: like.size, look: like.look, shift: 0.0, point: like.point, drawn: Vec::new(), object: self.object }
    }
}

/// 行を置く箱と性質。
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// 箱の幅と高さ。
    sides: [f32; 2],
    /// タブの止まりの間隔。
    tab: f32,
    /// 行の間隔。
    spacing: Pitch,
    /// 折り返しの方法。
    wrapping: Wrapping,
    /// 入りきらない文字の切り方。
    trimming: Trimming,
    /// 切り詰めの印。
    sign: Option<Sign>,
    /// 高さに入る最後の行を、折り返せる所まで続けるか。
    strict: bool,
    /// 行の中の揃え (DWRITE_TEXT_ALIGNMENT)。
    alignment: u32,
    /// 読む向きが右からか。
    backward: bool,
    /// 機械の ANSI コードページ。
    page: CodePage,
}

impl Composed {
    /// 行ごとのまとまりの数。
    ///
    /// # 契約
    /// - 後: 行の順のまとまりの数 @test(sake::guests dwturn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数の和は [`sake_dwrite_core::wrap::lines`] が決める
    fn counts(&self) -> Vec<usize> {
        self.lines.iter().map(|line| line.line.clusters).collect()
    }

    /// 行の高さの和。
    ///
    /// # 契約
    /// - 後: 見える行の高さの和 @test(sake::guests dwspacing::the_default_host_matches_windows)
    pub(super) fn height(&self) -> f32 {
        self.lines.iter().map(|line| line.row.height).sum()
    }

    /// 全体の左の端と、空白を除く幅と含む幅。
    ///
    /// # 契約
    /// - 後: 見える行の [`bounds`] @test(sake::guests dwspacing::the_default_host_matches_windows)
    pub(super) fn bounds(&self) -> Across {
        let shown: Vec<Across> = self.lines.iter().filter_map(|line| line.row.shown.then_some(line.across)).collect();
        bounds(&shown)
    }
}

/// まとまりの並び `pieces` を `frame` の行に置く。`empty` は文字の無い行の書体の寸法。
///
/// # 契約
/// - 拒む: [`stretched`] の `End`。両端揃えの行を切り詰めるなら `End`
/// - 後: 上の端を除く寸法 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn placed(api: &'static str, frame: Frame, mut pieces: Vec<Piece>, empty: Rise) -> Result<Composed, End> {
    let [side, tall] = frame.sides;
    let clusters: Vec<Cluster> = pieces.iter().map(|piece| piece.cluster).collect();
    let mut bottom = 0.0;
    let lines = lines(&clusters, side, frame.wrapping, frame.tab, |range| {
        let (above, first) = (bottom, range.start);
        bottom += spaced(tallest(pieces.get(range).absent_default(Absent::PastEnd), empty), frame.spacing).height;
        frame.strict && (above < tall || first == 0) && bottom >= tall
    });
    let (mut first, mut rises) = (0_usize, Vec::with_capacity(lines.len()));
    for line in &lines {
        let next = first.saturating_add(line.clusters);
        rises.push(tallest(pieces.get(first..next).absent_default(Absent::PastEnd), empty));
        first = next;
    }
    let rows = rows(&rises, frame.spacing, (frame.trimming.granularity != 0).then_some(tall));
    let (count, mut first) = (pieces.len(), 0_usize);
    let mut placed: Vec<Placed> = Vec::with_capacity(lines.len());
    for (index, (line, row)) in lines.iter().zip(&rows).enumerate() {
        let next = first.saturating_add(line.clusters);
        let own = pieces.get_mut(first..next).absent_default(Absent::PastEnd);
        first = next;
        let hidden = frame.trimming.delimiter == 0 && rows.get(index.saturating_add(1)).is_some_and(|below| !below.shown);
        let wide = frame.trimming.granularity != 0 && line.width > side;
        let trimmed = wide || !row.shown || hidden;
        let mut across = Across { left: 0.0, width: line.width, whole: line.whole };
        let stretches = frame.alignment == 3 && (line.width > side || line.newline == 0 && next < count);
        if stretches {
            if trimmed {
                return Err(unsupported(api, DwriteCase::JustifiedTrim));
            }
            stretched(api, frame.page, own, side - line.width)?;
        }
        let (mut at, end) = (0.0, inked(own.iter().map(|piece| &piece.cluster)));
        for (index, piece) in own.iter_mut().enumerate() {
            let after = piece.cluster.after(at, frame.tab);
            if piece.cluster.role == Role::Tab {
                piece.cluster.width = after - at;
            }
            at = after;
            if stretches {
                across.whole = at;
                across.width = if index < end { at } else { across.width };
            }
        }
        let (mut kept, mut sign) = (Kept { head: own.len(), tail: own.len() }, None);
        if trimmed {
            let room = side - frame.sign.map(|sign| sign.width).absent(Absent::Omitted, 0.0);
            let width;
            (kept, width) = if wide || hidden { cut(&units(own), room, trim_of(frame.trimming)) } else { (kept, line.width) };
            sign = frame.sign.zip(own.first()).map(|(sign, like)| sign.piece(like));
            across.width = width + frame.sign.map(|sign| sign.width).absent(Absent::Omitted, 0.0);
            across.whole = across.width;
        }
        if sign.is_some() && frame.backward {
            return Err(unsupported(api, DwriteCase::BackwardText));
        }
        across.left = left_of((across.width, across.whole), side, frame.alignment, frame.backward);
        placed.push(Placed { line: *line, row: *row, across, trimmed, kept, sign });
    }
    Ok(Composed { pieces, lines: placed, top: 0.0, turned: Vec::new() })
}

/// 右から読む文字か、文字の向きを決める印か (Unicode の Bidi_Class の R・AL・AN と、向きの印。割り当ての無い文字も、右から読む文字の範囲に含む)。
///
/// # 契約
/// - 後: 右から読む文字の範囲に入れば真 @kani(dwrite_layout_wrapping)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
pub(super) const fn is_backward(point: u32) -> bool {
    matches!(point, 0x590..=0x8FF | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x1_0800..=0x1_0FFF | 0x1_E800..=0x1_EFFF)
}

/// レイアウト `this` の寸法を `words` で書く。`total` は項目の数の出力先 (数を書かない関数では `None`)。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか [`composed`] の `End`。書けない出力先は access violation
/// - 後: 向きの食い違いは数を 0 にして、他は何も書かずにその失敗 @test(sake::guests dwjustcl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Option<Va>), _) -> Result<Reply, End>)]
fn answered_with(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, total): (u32, Option<Va>), words: impl FnOnce(&mut Ctx<'_, '_, Dwrite>, Composed) -> Result<Reply, End>) -> Result<Reply, End> {
    let layout = layout_at(ctx, api, this)?.clone();
    match composed(ctx, api, &layout)? {
        Ok(composed) => words(ctx, composed),
        Err(failed) => match total.map(|total| given(ctx, total, &[0])).transpose()? {
            Some(Reply::Return(S_OK)) | None => Ok(Reply::Return(failed)),
            Some(reply) => Ok(reply),
        },
    }
}

/// 読む向きと行の進む向きが食い違うか。
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn conflicts(layout: &Layout) -> bool {
    let choices = &layout.format.choices;
    (choices.get(Choice::Reading) >= 2) != (choices.get(Choice::Flow) >= 2)
}

/// 全体の寸法 (DWRITE_TEXT_METRICS) の 9 語。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 左・上・幅・後ろの空白も含む幅・高さ・箱の幅と高さ・文字の向きの深さ ([`depth`]。左から読むなら 1)・行の数 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwturn::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn whole_words(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, composed: &Composed) -> Result<[u32; 9], End> {
    let layout = layout_at(ctx, api, this)?;
    let Across { left, width, whole } = composed.bounds();
    let [side, tall] = layout.sides;
    let depth = depth(&composed.turned, &composed.counts());
    let [left, top, width, whole, height] = [left, composed.top, width, whole, composed.height()].map(f32::to_bits);
    Ok([left, top, width, whole, height, side, tall, depth, measured(composed.lines.len())?])
}

/// IDWriteTextLayout::GetMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法を書いて S_OK @test(sake::guests dwlines::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_layout_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Metrics { this: this.0, out: out.get() })
}

/// IDWriteTextLayout2::GetMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法と、後ろの空白も含む高さ (高さと同じ) を書いて S_OK @test(sake::guests dwspacing::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_layout_metrics_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Metrics1 { this: this.0, out: out.get() })
}

/// 項目ごとの語の並び `items` を、`room` 個の入れ物 `out` へ写す。`total` は項目の数の出力先。
///
/// # 契約
/// - 拒む: 書けない出力先は access violation
/// - 後: 数を書き、入れ物が足りれば全てを写して S_OK、足りなければ何も写さずに E_NOT_SUFFICIENT_BUFFER @test(sake::guests dwlayobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &[Vec<u32>], (Va, u32, Va)) -> Result<Reply, End>)]
fn listed(ctx: &mut Ctx<'_, '_, Dwrite>, items: &[Vec<u32>], (out, room, total): (Va, u32, Va)) -> Result<Reply, End> {
    let count = measured(items.len())?;
    let counted = given(ctx, total, &[count])?;
    if count == 0 || !matches!(counted, Reply::Return(S_OK)) {
        return Ok(counted);
    }
    if room < count {
        return Ok(Reply::Return(E_NOT_SUFFICIENT_BUFFER));
    }
    given(ctx, out, &items.concat())
}

/// 行の寸法の語 (DWRITE_LINE_METRICS か、余りの置き方も持つ DWRITE_LINE_METRICS1)。
///
/// # 契約
/// - 後: 長さ・後ろの空白・改行・高さ・基線・切り詰めたかの 6 語。`more` なら行の前と後ろの余りも @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の語はどの値でも (並べるだけ)
fn line_words(composed: &Composed, more: bool) -> Vec<Vec<u32>> {
    let words = |Placed { line, row, trimmed, .. }: &Placed| {
        let mut words = vec![line.length, line.trailing, line.newline, row.height.to_bits(), row.baseline.to_bits(), u32::from(*trimmed)];
        if more {
            words.extend([row.before.to_bits(), row.after.to_bits()]);
        }
        words
    };
    composed.lines.iter().map(words).collect()
}

/// IDWriteTextLayout::GetLineMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 行ごとの 6 語の、[`listed`] の答え @test(sake::guests dwlines::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: false })
}

/// IDWriteTextLayout3::GetLineMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 行ごとの 8 語の、[`listed`] の答え @test(sake::guests dwspacing::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_metrics_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: true })
}

/// まとまりの長さと印 (DWRITE_CLUSTER_METRICS の後ろの語)。
///
/// # 契約
/// - 後: 下の 16 ビットが長さ、上が後ろで折り返せる 1・空白 2・改行 4・折り返せるハイフン 8・右から並ぶ (`turned`) 16 の和 @kani(dwrite_cluster_flags) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (詰めるだけ)
pub(super) fn cluster_flags(cluster: Cluster, turned: bool) -> u32 {
    let flag = |on: bool, bit: u32| if on { bit << 16 } else { 0 };
    u32::from(cluster.length) | flag(cluster.wraps, 1) | flag(cluster.is_white(), 2) | flag(cluster.role == Role::Newline || cluster.forced, 4) | flag(cluster.role == Role::SoftHyphen, 8) | flag(turned, 16)
}

/// IDWriteTextLayout::GetClusterMetrics。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: まとまりごとの幅と長さと印の、[`listed`] の答え @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_cluster_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, room, total): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    answer(ctx, Asked::Clusters { this: this.0, out: out.get(), room: room.0, total: total.get() })
}

/// 測り終えた (測るもののない) レイアウトの、頼まれた寸法を書く。
///
/// # 契約
/// - 拒む: [`answered_with`] の拒むもの
/// - 後: 全体の寸法、行ごとの寸法、まとまりごとの寸法を [`listed`] で書く @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Asked) -> Result<Reply, End>)]
pub(super) fn measured_answer(ctx: &mut Ctx<'_, '_, Dwrite>, asked: Asked) -> Result<Reply, End> {
    match asked {
        Asked::Metrics { this, out } => {
            const API: &str = "IDWriteTextLayout::GetMetrics";
            answered_with(ctx, API, (this, None), |ctx, composed| {
                let words = whole_words(ctx, API, this, &composed)?;
                given(ctx, Va::new(out), &words)
            })
        }
        Asked::Metrics1 { this, out } => {
            const API: &str = "IDWriteTextLayout2::GetMetrics";
            answered_with(ctx, API, (this, None), |ctx, composed| {
                let mut words = whole_words(ctx, API, this, &composed)?.to_vec();
                words.push(composed.height().to_bits());
                given(ctx, Va::new(out), &words)
            })
        }
        Asked::Lines { this, out, room, total, more } => {
            let api = if more { "IDWriteTextLayout3::GetLineMetrics" } else { "IDWriteTextLayout::GetLineMetrics" };
            answered_with(ctx, api, (this, Some(Va::new(total))), |ctx, composed| listed(ctx, &line_words(&composed, more), (Va::new(out), room, Va::new(total))))
        }
        Asked::Clusters { this, out, room, total } => {
            const API: &str = "IDWriteTextLayout::GetClusterMetrics";
            answered_with(ctx, API, (this, Some(Va::new(total))), |ctx, composed| {
                let mut items: Vec<Vec<u32>> = Vec::with_capacity(composed.pieces.len());
                for (index, piece) in composed.pieces.iter().enumerate() {
                    let turned = composed.turned.get(index).copied().absent_default(Absent::PastEnd);
                    items.push(vec![piece.cluster.width.to_bits(), cluster_flags(piece.cluster, turned)]);
                }
                listed(ctx, &items, (Va::new(out), room, Va::new(total)))
            })
        }
        Asked::Draw { this, context, renderer, origin } => painted_layout(ctx, this, context, renderer, origin),
    }
}
