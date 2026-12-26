//! 文字のまとまりを行に分ける規則。
//!
//! Windows 実機 (guest/dwlines.golden の 289 組) に一致する規則:
//! - 行は、幅に収まるまとまりの続く限りの、最後の折り返せる所で終わる。後ろの空白は幅を超えてもよく、次の行へ送らない。
//! - 折り返せる所が無ければ、いっぱいになった所で終わる。単語を割らない方法 (WHOLE_WORD) だけは次の折り返せる所まで続ける。
//!   文字ごとの方法 (CHARACTER) はいつもいっぱいの所で終わる。一つの行は必ず一つのまとまりを持つ。
//! - 改行の後は必ず次の行。文字列が空か改行で終われば、空の行が一つ続く。
//! - タブは次のタブの止まりまで進み、後ろの空白に数えない。

use core::ops::Range;

use sake_num::{Absent, OrAbsent as _};

/// 折り返しの方法 (DWRITE_WORD_WRAPPING)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrapping {
    /// 単語で折り返し、収まらない単語は割る (WRAP と EMERGENCY_BREAK)。
    Word,
    /// 折り返さない (NO_WRAP)。
    Never,
    /// 単語で折り返し、単語を割らない (WHOLE_WORD)。
    Whole,
    /// まとまりごとに折り返す (CHARACTER)。
    Character,
}

/// まとまりの役目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 見える字。
    Plain,
    /// 空白。
    Space,
    /// タブ。
    Tab,
    /// 後ろに LF の続く CR。
    Return,
    /// 改行。
    Newline,
    /// 折り返せるハイフン (幅は 0)。
    SoftHyphen,
}

/// 文字のまとまり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cluster {
    /// 送り幅 (タブは使わない)。
    pub width: f32,
    /// 文字列の単位の数。
    pub length: u16,
    /// 役目。
    pub role: Role,
    /// 後ろで折り返せるか。
    pub wraps: bool,
    /// 後ろで必ず折り返すか (行の中のオブジェクトの MUST_BREAK)。改行の数には数えない。
    pub forced: bool,
}

/// 一つの行。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// まとまりの数。
    pub clusters: usize,
    /// 文字列の単位の数。
    pub length: u32,
    /// 後ろの空白の単位の数 (改行を含む)。
    pub trailing: u32,
    /// 改行の単位の数。
    pub newline: u32,
    /// 後ろの空白を除く幅。
    pub width: f32,
    /// 後ろの空白も含む幅。
    pub whole: f32,
}

impl Cluster {
    /// 空白の印のまとまりか。
    ///
    /// # 契約
    /// - 後: 空白・タブ・CR・改行なら真 @kani(dwrite_line_roles)
    #[must_use]
    pub const fn is_white(self) -> bool {
        matches!(self.role, Role::Space | Role::Tab | Role::Return | Role::Newline)
    }

    /// 行の頭から `across` の所に置いた後の、行の頭からの位置。`tab` はタブの止まりの間隔。
    ///
    /// # 契約
    /// - 後: タブなら次の止まり、他は幅だけ進んだ所 @test(lines_follow_the_measured_rules) @test(sake::guests dwlines::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[must_use]
    pub fn after(self, across: f32, tab: f32) -> f32 {
        if self.role == Role::Tab { ((across / tab).floor() + 1.0) * tab } else { across + self.width }
    }

    /// [`Cluster::after`] の位置に進み、タブは進んだ分を幅にする。
    ///
    /// # 契約
    /// - 後: 戻りは [`Cluster::after`]。タブの幅は戻りと `across` の差で、他の幅は変わらない @test(a_seated_tab_is_as_wide_as_its_step)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[must_use]
    pub fn seat(&mut self, across: f32, tab: f32) -> f32 {
        let after = self.after(across, tab);
        if self.role == Role::Tab {
            self.width = after - across;
        }
        after
    }
}

/// まとまりの並び `rest` (空でない) の初めの行のまとまりの数。
///
/// # 契約
/// - 後: 1 から並びの長さまで。改行があればその後ろまで、`width` を超えなければ全て、超えれば単語の方法では最後の折り返せる所まで、
///   他は方法ごとの所の、続く空白まで。改行か必ず折り返すまとまりで終われば空白は含めない @test(lines_follow_the_measured_rules) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
fn taken(rest: &[Cluster], width: f32, wrapping: Wrapping, tab: f32) -> usize {
    let mut across = 0.0;
    let mut chance = None;
    let mut full = None;
    for (index, cluster) in rest.iter().enumerate() {
        let next = cluster.after(across, tab);
        if wrapping != Wrapping::Never && index > 0 && !cluster.is_white() && next > width {
            full = Some(index);
            break;
        }
        across = next;
        let count = index.saturating_add(1);
        if cluster.role == Role::Newline || cluster.forced {
            return count;
        }
        if cluster.wraps {
            chance = Some(count);
        }
    }
    let Some(full) = full else { return rest.len() };
    let end = match (wrapping, chance) {
        (Wrapping::Word | Wrapping::Whole, Some(chance)) => chance,
        (Wrapping::Whole, None) => {
            let mut end = full;
            for cluster in rest.iter().skip(full) {
                end = end.saturating_add(1);
                if cluster.wraps {
                    break;
                }
            }
            end
        }
        (Wrapping::Word, None) | (Wrapping::Character | Wrapping::Never, _) => full,
    };
    // 折り返せる所で切った行は、そこで終わる: 後ろに空白の印のまとまり (折り返さない空白) があっても次の行に送る
    // (guest/dwlines.golden の glued)。
    if chance == Some(end) && matches!(wrapping, Wrapping::Word | Wrapping::Whole) {
        return end;
    }
    let mut count = end;
    // 改行か必ず折り返すまとまりで切った行は、続く空白を次の行に送る (guest/dwinline.golden の glued・hard)。
    let forced = end.checked_sub(1).and_then(|last| rest.get(last)).is_some_and(|last| last.role == Role::Newline || last.forced);
    for cluster in rest.iter().skip(if forced { rest.len() } else { end }) {
        if !cluster.is_white() {
            break;
        }
        count = count.saturating_add(1);
        if cluster.role == Role::Newline || cluster.forced {
            break;
        }
    }
    count
}

/// まとまりの並び `clusters` の行の寸法。
///
/// # 契約
/// - 後: 長さの和、タブでない後ろの空白の長さと、それを除く幅と含む幅、終わりの改行の長さ (CR と LF なら両方) @test(lines_follow_the_measured_rules) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
fn measured_line(clusters: &[Cluster], tab: f32) -> Line {
    let mut line = Line { clusters: clusters.len(), length: 0, trailing: 0, newline: 0, width: 0.0, whole: 0.0 };
    for cluster in clusters {
        let length = u32::from(cluster.length);
        line.length = line.length.saturating_add(length);
        line.whole = cluster.after(line.whole, tab);
        if cluster.is_white() && cluster.role != Role::Tab {
            line.trailing = line.trailing.saturating_add(length);
        } else {
            line.trailing = 0;
            line.width = line.whole;
        }
        line.newline = match cluster.role {
            Role::Return | Role::Newline => line.newline.saturating_add(length),
            Role::Plain | Role::Space | Role::Tab | Role::SoftHyphen => 0,
        };
    }
    line
}

/// 高さに入る最後の行の、まとまりの並び `rest` (空でない) の初めからの数。
///
/// # 契約
/// - 後: 1 から並びの長さまで。`width` を初めて超えるまとまりから先の、折り返せる最初の所まで。改行があればその後ろまで、超えなければ全て @test(lines_follow_the_measured_rules) @test(sake::guests dwjustcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
fn overrun(rest: &[Cluster], width: f32, wrapping: Wrapping, tab: f32) -> usize {
    let (mut across, mut count) = (0.0, 0_usize);
    let mut crossed = false;
    for cluster in rest {
        across = cluster.after(across, tab);
        count = count.saturating_add(1);
        crossed |= across > width;
        let splits = match wrapping {
            Wrapping::Never => false,
            Wrapping::Character => true,
            Wrapping::Word | Wrapping::Whole => cluster.wraps,
        };
        if cluster.role == Role::Newline || cluster.forced || crossed && splits {
            break;
        }
    }
    count
}

/// まとまりの並び `clusters` を、幅 `width` の行に分ける。`tab` はタブの止まりの間隔。`last` は、分けた行のまとまりの範囲ごとに、
/// 高さに入る最後の行かを答える。
///
/// # 契約
/// - 後: [`taken`] の数ずつの行。`last` が真の行は [`overrun`] の数。空の並びか改行の終わりの後には空の行が一つ @test(lines_follow_the_measured_rules) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
pub fn lines(clusters: &[Cluster], width: f32, wrapping: Wrapping, tab: f32, mut last: impl FnMut(Range<usize>) -> bool) -> Vec<Line> {
    let mut lines = Vec::new();
    let (mut rest, mut first) = (clusters, 0_usize);
    while !rest.is_empty() {
        let mut count = taken(rest, width, wrapping, tab).max(1);
        if last(first..first.saturating_add(count)) {
            count = overrun(rest, width, wrapping, tab).max(1);
        }
        first = first.saturating_add(count);
        let (line, after) = rest.split_at_checked(count).absent(Absent::PastEnd, (rest, &[]));
        lines.push(measured_line(line, tab));
        rest = after;
    }
    if clusters.last().is_none_or(|last| last.role == Role::Newline) {
        lines.push(measured_line(&[], tab));
    }
    lines
}

/// 番号 `value` (DWRITE_WORD_WRAPPING) の折り返しの方法。`trimming` は切り詰める性質があるか。
///
/// # 契約
/// - 後: 切り詰めるなら WRAP は単語を割らない @kani(dwrite_layout_wrapping) @test(sake::guests dwjustcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (据える側が範囲を確かめる)
#[must_use]
pub const fn wrapping_of(value: u32, trimming: bool) -> Wrapping {
    match value {
        0 if trimming => Wrapping::Whole,
        1 => Wrapping::Never,
        3 => Wrapping::Whole,
        4 => Wrapping::Character,
        _ => Wrapping::Word,
    }
}

/// まとまりの長さと印 (DWRITE_CLUSTER_METRICS の後ろの語)。
///
/// # 契約
/// - 後: 下の 16 ビットが長さ、上が後ろで折り返せる 1・空白 2・改行 4・折り返せるハイフン 8・右から並ぶ (`turned`) 16 の和 @kani(dwrite_cluster_flags) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (詰めるだけ)
#[must_use]
pub fn cluster_flags(cluster: Cluster, turned: bool) -> u32 {
    let flag = |on: bool, bit: u32| if on { bit << 16 } else { 0 };
    u32::from(cluster.length) | flag(cluster.wraps, 1) | flag(cluster.is_white(), 2) | flag(cluster.role == Role::Newline || cluster.forced, 4) | flag(cluster.role == Role::SoftHyphen, 8) | flag(turned, 16)
}

#[cfg(test)]
mod tests;
