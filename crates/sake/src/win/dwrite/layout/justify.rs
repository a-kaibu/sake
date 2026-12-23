//! 両端揃え (DWRITE_TEXT_ALIGNMENT_JUSTIFIED) の行の、余りの分け方。
//!
//! Windows 実機 (guest/dwjustcl.golden・dwjustset.golden) に一致する規則:
//! - 分ける所はまとまりの前と後ろの縁で、行の両端の縁には分けない。空白は後ろの縁だけ。
//! - 広げるときは、初めに空白と詰めて書く字 (漢字とかな)、次に他の字を、縁ごとの限りに比例して広げる。まだ余れば初めの縁へ等しく分ける。
//! - 縮めるときは、全ての縁を限りに比例して縮め、限りで止まる。
//! - 次の段へ送る余りは、まとまりごとの和を順に引いた残りで、[`f32::EPSILON`] 以下なら無いのと同じ。

use crate::run::CodePage;

/// 広がり方の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) enum Stretch {
    /// 空白。初めに広がる。
    Space,
    /// 詰めて書く字 (漢字・かな)。初めに広がる。
    Block,
    /// 他の字。後で広がる。
    Discrete,
    /// 全角の空白。広がらず、後ろの縁だけ縮む。
    Wide,
    /// 広がらず縮まない字 (書体の無い文字・結合する文字)。
    Fixed,
}

/// 分ける段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// 初めに広げる。
    First,
    /// 後で広げる。
    Second,
    /// 縮める。
    Shrink,
}

/// 広がり方の表の、番号のビットの数。上に範囲の初めの文字が入る (build/stretch.rs と同じ)。
const STRETCH_BITS: u32 = 3;

/// 文字の範囲の広がり方の表 (build/stretch.rs が作る 4 バイトずつの語)。機械の書体が違えば、代わりの書体で書く文字の広がり方も違う。
static WESTERN_STRETCHES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dwstretch_WESTERN.bin"));

/// 日本語版の機械の表。
static JAPANESE_STRETCHES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dwstretch_JAPANESE.bin"));

/// ANSI コードページ `page` の機械での、文字 `point` の広がり方。一つの字の縁の決まりに合わない文字は `None`。
///
/// # 契約
/// - 拒む: 縁の決まりに合わない文字なら `None`
/// - 後: 測った表の、文字の入る範囲の広がり方 @test(every_character_has_its_measured_stretch)
///
/// 篩型で絞らない: 文字はどの値でも (表に無ければ `None`)
#[flux_rs::spec(fn(CodePage, u32) -> Option<Stretch>)]
pub(in crate::win::dwrite) fn stretch_of(page: CodePage, point: u32) -> Option<Stretch> {
    let stretches = match page {
        CodePage::Western => WESTERN_STRETCHES,
        CodePage::Japanese => JAPANESE_STRETCHES,
    };
    let (words, _) = stretches.as_chunks::<4>();
    let after = words.partition_point(|word| u32::from_le_bytes(*word) >> STRETCH_BITS <= point);
    let word = u32::from_le_bytes(*words.get(after.checked_sub(1)?)?);
    Stretch::numbered(word & !(u32::MAX << STRETCH_BITS))
}

impl Stretch {
    /// 表の番号 `number` の広がり方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号なら `None`
    /// - 後: 1 から 5 の番号の広がり方、他は `None` @test(every_character_has_its_measured_stretch)
    ///
    /// 篩型で絞らない: 番号はどの値でも (知らなければ `None`)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    const fn numbered(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Space),
            2 => Some(Self::Block),
            3 => Some(Self::Discrete),
            4 => Some(Self::Wide),
            5 => Some(Self::Fixed),
            _ => None,
        }
    }

    /// 段 `stage` で、一つの縁に分ける限り (字の大きさに対する割合)。その段で分けなければ `None`。
    ///
    /// # 契約
    /// - 拒む: その段で分けない広がり方なら `None`
    /// - 後: 広げる限りは空白 1/2・詰めて書く字 1/4 (初めの段)、他の字 1/8 (後の段)。縮める限りは空白 1/4、他 1/32。動かない字は無し @test(leftovers_are_split_by_the_measured_rules) @test(sake::guests dwjustcl::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Stage) -> Option<f32>)]
    const fn limit(self, stage: Stage) -> Option<f32> {
        match (stage, self) {
            (Stage::First, Self::Space) => Some(0.5),
            (Stage::First, Self::Block) => Some(0.25),
            (Stage::Second, Self::Discrete) => Some(0.125),
            (Stage::Shrink, Self::Space | Self::Wide) => Some(-0.25),
            (Stage::Shrink, Self::Block | Self::Discrete) => Some(-0.03125),
            (_, Self::Fixed) | (Stage::First, Self::Discrete | Self::Wide) | (Stage::Second, Self::Space | Self::Block | Self::Wide) => None,
        }
    }

    /// 前の縁にも分けるか。
    ///
    /// # 契約
    /// - 後: 空白でも動かない字でもなければ真 @test(leftovers_are_split_by_the_measured_rules)
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn leads(self) -> bool {
        matches!(self, Self::Block | Self::Discrete)
    }
}

/// 揃える行の一つのまとまり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Seat {
    /// 広がり方。
    pub(in crate::win::dwrite) stretch: Stretch,
    /// 字の大きさ。
    pub(in crate::win::dwrite) size: f32,
}

/// 一つのまとまりの前と後ろの縁に足す幅。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::win::dwrite) struct Edges {
    /// 前 (字の並びをずらす)。
    pub(in crate::win::dwrite) before: f32,
    /// 後ろ。
    pub(in crate::win::dwrite) after: f32,
}

/// 分ける途中の一つのまとまり: 使える縁と、足した幅。
struct Open {
    seat: Seat,
    before: bool,
    after: bool,
    added: Edges,
}

impl Open {
    /// 段 `stage` での限り `(前, 後ろ)`。使えない縁は 0。
    ///
    /// # 契約
    /// - 後: 使える縁の、大きさを掛けた [`Stretch::limit`] @test(leftovers_are_split_by_the_measured_rules)
    #[flux_rs::spec(fn(&Self, Stage) -> Edges)]
    fn limits(&self, stage: Stage) -> Edges {
        let limit = self.seat.stretch.limit(stage).unwrap_or(0.0) * self.seat.size;
        Edges { before: if self.before { limit } else { 0.0 }, after: if self.after { limit } else { 0.0 } }
    }

    /// 縁に幅を足す。
    ///
    /// # 契約
    /// - 後: 前と後ろのそれぞれの和 @test(leftovers_are_split_by_the_measured_rules)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Edges))]
    fn add(&mut self, more: Edges) {
        self.added.before += more.before;
        self.added.after += more.after;
    }
}

/// 段 `stage` の縁へ、余り `slack` を限りに比例して足した後の余り。
///
/// # 契約
/// - 後: 足した幅は限りを超えない。限りの和が 0 なら `slack` のまま @test(leftovers_are_split_by_the_measured_rules)
/// - 変える: open
#[flux_rs::spec(fn(&mut [Open], Stage, f32) -> f32)]
fn spread(open: &mut [Open], stage: Stage, slack: f32) -> f32 {
    let mut room = 0.0;
    for seat in open.iter() {
        let limits = seat.limits(stage);
        room += limits.before;
        room += limits.after;
    }
    if room == 0.0 || slack.abs() <= f32::EPSILON {
        return slack;
    }
    let part = (slack / room).min(1.0);
    let mut left = slack;
    for seat in open {
        let limits = seat.limits(stage);
        let more = Edges { before: limits.before * part, after: limits.after * part };
        seat.add(more);
        left -= more.before + more.after;
    }
    left
}

/// 行の幅の余り `slack` (負なら縮める) を分けた、まとまりごとの縁の幅。
///
/// # 契約
/// - 後: 行のまとまりと同じ数。行の両端の縁は 0 @test(leftovers_are_split_by_the_measured_rules) @test(sake::guests dwjustcl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Seat], f32) -> Vec<Edges>)]
pub(in crate::win::dwrite) fn justified(seats: &[Seat], slack: f32) -> Vec<Edges> {
    let last = seats.len().saturating_sub(1);
    let mut open: Vec<Open> = Vec::with_capacity(seats.len());
    for (index, seat) in seats.iter().enumerate() {
        open.push(Open { seat: *seat, before: index > 0 && seat.stretch.leads(), after: index < last, added: Edges::default() });
    }
    if slack < 0.0 {
        spread(&mut open, Stage::Shrink, slack);
    } else {
        let left = spread(&mut open, Stage::First, slack);
        let left = spread(&mut open, Stage::Second, left);
        share(&mut open, left);
    }
    open.into_iter().map(|seat| seat.added).collect()
}

/// 限りまで広げた後の余り `left` を、初めの段の縁へ等しく分ける。
///
/// # 契約
/// - 後: 初めの段の縁の全てに、縁の数で割った幅を足す @test(leftovers_are_split_by_the_measured_rules)
/// - 変える: open
#[flux_rs::spec(fn(&mut [Open], f32))]
fn share(open: &mut [Open], left: f32) {
    let mut edges = 0.0;
    for seat in open.iter() {
        let limits = seat.limits(Stage::First);
        edges += if limits.before > 0.0 { 1.0 } else { 0.0 };
        edges += if limits.after > 0.0 { 1.0 } else { 0.0 };
    }
    if edges == 0.0 || left <= f32::EPSILON {
        return;
    }
    let each = left / edges;
    for seat in open {
        let limits = seat.limits(Stage::First);
        seat.add(Edges { before: if limits.before > 0.0 { each } else { 0.0 }, after: if limits.after > 0.0 { each } else { 0.0 } });
    }
}
