//! 行分けの試験。期待する値は Windows 実機 (guest/dwlines.golden・dwjustcl.golden) の出力の規則。

use proptest::prelude::*;

use super::{Cluster, Line, Role, Wrapping, lines};

/// 役目の文字の並びのまとまり: `a` は幅 8 の字、`_` は折り返せる空白、`>` はタブ、`r` は CR、`n` は改行、`-` は折り返せる幅 0 のハイフン。
fn clusters(text: &str) -> Vec<Cluster> {
    let one = |letter| {
        let (role, wraps, width) = match letter {
            '_' => (Role::Space, true, 8.0),
            '>' => (Role::Tab, true, 0.0),
            'r' => (Role::Return, false, 0.0),
            'n' => (Role::Newline, true, 0.0),
            '-' => (Role::SoftHyphen, true, 0.0),
            _ => (Role::Plain, false, 8.0),
        };
        Cluster { width, length: 1, role, wraps, forced: false }
    };
    let mut made: Vec<Cluster> = text.chars().map(one).collect();
    if let Some(last) = made.last_mut() {
        last.wraps = true;
    }
    made
}

/// dwlines の words・spaces・crlf・tabs の行の長さ・後ろの空白・改行と幅。
#[test]
fn lines_follow_the_measured_rules() {
    let shown = |text: &str, width: f32, wrapping| lines(&clusters(text), width, wrapping, 64.0, |_| false).iter().map(|line| (line.length, line.trailing, line.newline)).collect::<Vec<_>>();
    let words = "aaaaa_aaaaa_aaa";
    assert_eq!(shown(words, 50.0, Wrapping::Word), [(6, 1, 0), (6, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Word), [(4, 0, 0), (2, 1, 0), (4, 0, 0), (2, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Whole), [(6, 1, 0), (6, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Character), [(4, 0, 0), (4, 0, 0), (4, 1, 0), (3, 0, 0)]);
    assert_eq!(shown(words, 32.0, Wrapping::Never), [(15, 0, 0)]);
    assert_eq!(shown("__a___a__", 0.0, Wrapping::Word), [(2, 2, 0), (4, 3, 0), (3, 2, 0)]);
    assert_eq!(shown("a_rnarn", 100.0, Wrapping::Word), [(4, 3, 2), (3, 2, 2), (0, 0, 0)]);
    assert_eq!(shown("", 0.0, Wrapping::Word), [(0, 0, 0)]);
    let last = |text: &str, width: f32, wrapping| lines(&clusters(text), width, wrapping, 64.0, |range| range.start == 0).iter().map(|line| line.length).collect::<Vec<_>>();
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Word), [7, 3]);
    assert_eq!(last("ab_cde__fg", 21.0, Wrapping::Whole), [3, 5, 2]);
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Character), [6, 4]);
    assert_eq!(last("ab_cde__fg", 44.0, Wrapping::Never), [10]);
    let tabbed = lines(&clusters("a>aa>>a"), 1000.0, Wrapping::Word, 64.0, |_| false);
    assert_eq!(tabbed.iter().map(|line| (line.length, line.trailing, line.width.to_bits())).collect::<Vec<_>>(), [(7, 0, 200.0f32.to_bits())]);
}

/// 幅を超えて単語を割らないまとまりが必ず折り返すなら、続く空白は次の行 (guest/dwinline.golden の glued)。
#[test]
fn a_forced_break_leaves_the_blanks_behind() {
    let plain = |role, width, forced| Cluster { width, length: 1, role, wraps: forced || role == Role::Space, forced };
    let clusters = [plain(Role::Plain, 8.0, false), plain(Role::Plain, 40.0, true), plain(Role::Space, 8.0, false), plain(Role::Plain, 8.0, false)];
    let made = lines(&clusters, 16.0, Wrapping::Whole, 64.0, |_| false);
    assert_eq!(made.iter().map(|line| line.clusters).collect::<Vec<_>>(), [2, 2]);
}

/// 幅を超える単語が改行で終わるなら、続く空白は次の行 (guest/dwinline.golden の hard)。
#[test]
fn a_newline_leaves_the_blanks_behind() {
    let made = lines(&clusters("abn_cd"), 8.0, Wrapping::Whole, 64.0, |_| false);
    assert_eq!(made.iter().map(|line| line.clusters).collect::<Vec<_>>(), [3, 1, 2]);
}

/// 幅が整数の (和が誤差なく出る) まとまりの並び。タブの止まりは別に調べる。
fn any_clusters() -> impl Strategy<Value = Vec<Cluster>> {
    let one = (0u8..12, 1u16..3, any::<bool>(), 0u8..8).prop_map(|(width, length, wraps, kind)| {
        let (role, forced) = match kind {
            0 => (Role::Space, false),
            1 => (Role::Newline, false),
            2 => (Role::Plain, true),
            _ => (Role::Plain, false),
        };
        // 改行と必ず折り返すまとまりは、折り返せる (分割の規則と行の中のオブジェクトの条件がそう作る)。
        Cluster { width: f32::from(width), length, role, wraps: wraps || forced || role == Role::Newline, forced }
    });
    prop::collection::vec(one, 0..10)
}

fn wrappings() -> impl Strategy<Value = Wrapping> {
    prop::sample::select(vec![Wrapping::Word, Wrapping::Never, Wrapping::Whole, Wrapping::Character])
}

/// 行のまとまりの範囲。空の行は含めない。
fn ranges(made: &[Line]) -> Vec<(usize, usize)> {
    let mut at = 0_usize;
    made.iter().filter(|line| line.clusters > 0).map(|line| {
        let first = at;
        at = at.saturating_add(line.clusters);
        (first, at)
    }).collect()
}

/// 後ろの空白を除いた幅。
fn inked(line: &[Cluster]) -> f32 {
    let end = line.iter().rposition(|cluster| !cluster.is_white()).map_or(0, |last| last.saturating_add(1));
    line[..end].iter().map(|cluster| cluster.width).sum()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 行は、まとまりを順に一つも失わずに分ける。改行と必ず折り返すまとまりは行の終わりにだけ在り、行の寸法はまとまりの和になる。
    #[test]
    fn lines_partition_the_clusters(clusters in any_clusters(), width in 0u8..40, wrapping in wrappings()) {
        let made = lines(&clusters, f32::from(width), wrapping, 64.0, |_| false);
        prop_assert_eq!(made.iter().map(|line| line.clusters).sum::<usize>(), clusters.len());
        for (first, end) in ranges(&made) {
            let line = &clusters[first..end];
            prop_assert!(line.iter().take(line.len().saturating_sub(1)).all(|cluster| cluster.role != Role::Newline && !cluster.forced));
        }
        for (line, (first, end)) in made.iter().filter(|line| line.clusters > 0).zip(ranges(&made)) {
            let taken = &clusters[first..end];
            prop_assert_eq!(line.length, taken.iter().map(|cluster| u32::from(cluster.length)).sum::<u32>());
            prop_assert_eq!(line.width, inked(taken));
            prop_assert_eq!(line.whole, taken.iter().map(|cluster| cluster.width).sum::<f32>());
        }
        let trailing_empty = made.last().is_some_and(|line| line.clusters == 0);
        prop_assert_eq!(trailing_empty, clusters.last().is_none_or(|last| last.role == Role::Newline));
    }

    /// 折り返さない方法でなければ、幅を超える行は、そこより前に折り返せる所が無かった行だけ。
    #[test]
    fn wide_lines_had_no_earlier_chance(clusters in any_clusters(), width in 0u8..40, wrapping in wrappings()) {
        let width = f32::from(width);
        let made = lines(&clusters, width, wrapping, 64.0, |_| false);
        for (first, end) in ranges(&made) {
            let line = &clusters[first..end];
            if wrapping == Wrapping::Never || inked(line) <= width {
                continue;
            }
            let last_ink = line.iter().rposition(|cluster| !cluster.is_white()).unwrap_or(0);
            match wrapping {
                Wrapping::Character => prop_assert_eq!(last_ink, 0, "{:?} {}", clusters, width),
                Wrapping::Word => prop_assert!(last_ink == 0 || line[..last_ink].iter().enumerate().all(|(index, cluster)| !cluster.wraps || inked(&line[..=index.saturating_add(1)]) > width || index.saturating_add(1) > last_ink), "{:?} {}", clusters, width),
                Wrapping::Whole => prop_assert!(line[..last_ink].iter().enumerate().all(|(index, cluster)| !cluster.wraps || inked(&line[..=index]) > width), "{:?} {}", clusters, width),
                Wrapping::Never => {}
            }
        }
    }

    /// 単語で折り返す行は、幅に収まる後ろの折り返せる所まで続く。
    #[test]
    fn word_lines_end_at_the_last_chance(clusters in any_clusters(), width in 0u8..40, whole in any::<bool>()) {
        let width = f32::from(width);
        let made = lines(&clusters, width, if whole { Wrapping::Whole } else { Wrapping::Word }, 64.0, |_| false);
        for (first, end) in ranges(&made) {
            for later in end.saturating_add(1)..=clusters.len() {
                let line = &clusters[first..later];
                let open = line.iter().take(line.len().saturating_sub(1)).all(|cluster| cluster.role != Role::Newline && !cluster.forced);
                prop_assert!(!(open && line.last().is_some_and(|last| last.wraps) && inked(line) <= width), "{:?} {} {}", clusters, width, later);
            }
        }
    }

    /// 次の行の初めのまとまりは、前の行に入らなかったから次の行に在る: 前の行にそれを足した行は、幅を超える。
    #[test]
    fn character_lines_are_as_long_as_they_fit(clusters in any_clusters(), width in 0u8..40) {
        let width = f32::from(width);
        let made = lines(&clusters, width, Wrapping::Character, 64.0, |_| false);
        for (first, end) in ranges(&made) {
            let Some(next) = clusters.get(end) else { continue };
            let last = &clusters[end.saturating_sub(1)];
            if last.role == Role::Newline || last.forced {
                continue;
            }
            prop_assert!(!next.is_white());
            prop_assert!(clusters[first..=end].iter().map(|cluster| cluster.width).sum::<f32>() > width, "{:?} {}", clusters, width);
        }
    }

    #[test]
    fn a_seated_tab_is_as_wide_as_its_step(across in 0_u16..1000, tab in 1_u16..100, width in 0_u16..100) {
        let mut cluster = Cluster { width: f32::from(width), length: 1, role: Role::Tab, wraps: false, forced: false };
        let after = cluster.seat(f32::from(across), f32::from(tab));
        prop_assert_eq!(cluster.width.to_bits(), (after - f32::from(across)).to_bits());
        prop_assert!(cluster.width > 0.0 && cluster.width <= f32::from(tab));
        let mut plain = Cluster { width: f32::from(width), length: 1, role: Role::Plain, wraps: false, forced: false };
        prop_assert_eq!(plain.seat(f32::from(across), f32::from(tab)).to_bits(), (f32::from(across) + f32::from(width)).to_bits());
        prop_assert_eq!(plain.width.to_bits(), f32::from(width).to_bits());
    }
}

/// 折り返せる所で切った行は、後ろの折り返さない空白を次の行に送る (guest/dwlines.golden の glued)。
#[test]
fn a_chance_leaves_a_no_break_space_to_the_next_line() {
    let of = |role, wraps| Cluster { width: 8.0, length: 1, role, wraps, forced: false };
    let glued = [of(Role::Plain, true), of(Role::Space, false), of(Role::Plain, true)];
    let made = lines(&glued, 1.0, Wrapping::Word, 64.0, |_| false);
    assert_eq!(made.iter().map(|line| line.clusters).collect::<Vec<_>>(), [1, 1, 1]);
}
