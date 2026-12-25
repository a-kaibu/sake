//! 値をレジスタに割り当てる。

use std::collections::BTreeMap;

use crate::lower::clean::{needs, reads, sources, walk};
use crate::lower::code::{Step, Target};
use crate::lower::live::{Lane, clashes};

/// 値の成分ごとの、レジスタと成分。
pub(super) type Seats = BTreeMap<Lane, (u32, u8)>;

/// どの文も書かない成分。決められなかった番号の代わりに置き、[`seated`] が断る。
pub(super) const NOWHERE: Lane = (usize::MAX, 0);

/// レジスタの数の上限。
const LIMIT: u32 = 4096;

/// 書かれる順の、値とその成分。
///
/// # 契約
/// - 後: 書かれる順の、値とその成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> Vec<(usize, Vec<u8>)>)]
fn values(steps: &[Step]) -> Vec<(usize, Vec<u8>)> {
    let mut made: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut at: BTreeMap<usize, usize> = BTreeMap::new();
    let mut add = |(value, lane): Lane| {
        let number = *at.entry(value).or_insert_with(|| {
            made.push((value, Vec::new()));
            made.len().saturating_sub(1)
        });
        if let Some((_, lanes)) = made.get_mut(number)
            && !lanes.contains(&lane)
        {
            lanes.push(lane);
        }
    };
    walk(steps, &mut |step| match step {
        Step::Do(own) => {
            for out in own.outs.iter().flatten() {
                if let Target::Value(value) = out.target {
                    out.lanes.iter().for_each(|&(lane, _)| add((value, lane)));
                }
            }
        }
        Step::Copy(copies) => copies.iter().for_each(|&(to, _)| add(to)),
        Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
    });
    for (_, lanes) in &mut made {
        lanes.sort_unstable();
    }
    made
}

/// 写しでつながる成分の組。
///
/// # 契約
/// - 後: 写しでつながる成分の組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> BTreeMap<Lane, Vec<Lane>>)]
fn friends(steps: &[Step]) -> BTreeMap<Lane, Vec<Lane>> {
    let mut made: BTreeMap<Lane, Vec<Lane>> = BTreeMap::new();
    walk(steps, &mut |step| {
        if let Step::Copy(copies) = step {
            for &(to, cell) in copies {
                if let Some(from) = cell.lane().filter(|_| cell.bare()) {
                    made.entry(to).or_default().push(from);
                    made.entry(from).or_default().push(to);
                }
            }
        }
    });
    made
}

/// 命令 `steps` の値を割り当てる。答えは割り当てと、使ったレジスタの数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 命令 `steps` の値を割り当てる。答えは割り当てと、使ったレジスタの数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> Option<(Seats, u32)>)]
pub(super) fn allocate(steps: &[Step]) -> Option<(Seats, u32)> {
    let clashes = clashes(steps);
    let friends = friends(steps);
    let mut seats = Seats::new();
    let mut count = 0;
    for (value, lanes) in values(steps) {
        let taken = |seats: &Seats, lane: u8, seat: (u32, u8)| clashes.of((value, lane)).is_some_and(|others| others.iter().any(|other| seats.get(other) == Some(&seat)));
        let hinted = lanes.iter().find_map(|&lane| {
            friends.get(&(value, lane)).into_iter().flatten().find_map(|friend| {
                let (register, _) = *seats.get(friend)?;
                let own: Option<Vec<(u32, u8)>> = lanes
                    .iter()
                    .map(|&lane| friends.get(&(value, lane))?.iter().filter_map(|other| seats.get(other)).find(|seat| seat.0 == register).copied())
                    .collect();
                own.filter(|own| {
                    own.iter().zip(&lanes).all(|(&seat, &lane)| !taken(&seats, lane, seat))
                        && own.iter().enumerate().all(|(at, seat)| !own.iter().take(at).any(|other| other == seat))
                })
            })
        });
        let own = match hinted {
            Some(own) => own,
            None => (0..LIMIT).find_map(|register| {
                let free: Vec<(u32, u8)> =
                    (0..4).map(|lane| (register, lane)).filter(|&seat| !lanes.iter().any(|&lane| taken(&seats, lane, seat))).take(lanes.len()).collect();
                (free.len() == lanes.len()).then_some(free)
            })?,
        };
        for (&lane, seat) in lanes.iter().zip(own) {
            count = count.max(seat.0.saturating_add(1));
            seats.insert((value, lane), seat);
        }
    }
    Some((seats, count))
}

/// 文 `steps` の読む値の成分が、どれも割り当て `seats` にあるか。
///
/// # 契約
/// - 後: 書かれないのに読まれる成分が一つも無ければ真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &Seats) -> bool)]
pub(super) fn seated(steps: &[Step], seats: &Seats) -> bool {
    let mut whole = true;
    walk(steps, &mut |step| {
        let read = if let Step::Do(own) = step { needs(own) } else { sources(step).into_iter().flat_map(reads).collect() };
        whole &= read.iter().all(|lane| seats.contains_key(lane));
    });
    whole
}
