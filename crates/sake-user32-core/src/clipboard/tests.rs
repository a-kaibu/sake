//! クリップボードの性質試験: 乱数の操作の列で、置いた手がちょうど一度だけ返り、開く者は一人で、知らせる窓は集合のように振る舞う。

use sake_ordered::BTreeSet;

use proptest::prelude::*;

use super::formats::{TextFormat, Texts, source, terminate};
use super::{Board, CF_LOCALE, Data, Format, Notice, PlacedBlock, Process, may_open, missing_texts};

type Model = Board<u8, u8>;

/// 一つの操作。手は置くたびに新しい番号か、持っている手を別の形式にも置く (`again`)。
#[derive(Clone, Debug)]
enum Op {
    Open(u8, Option<u8>),
    Close,
    Disowned,
    Empty,
    Place(u32, bool, bool),
    Keep(u32),
    Render(Option<u32>),
    Viewer(Option<u8>),
    Notice,
    Disown,
    Forget(u8),
    Quit(u8, Vec<u8>),
    Listen(u8),
    Ignore(u8),
}

/// 文字の形式と CF_LOCALE と、他の少しの形式が混ざる。
fn format() -> impl Strategy<Value = u32> {
    prop_oneof![Just(1u32), Just(7), Just(13), Just(16), 2u32..6]
}

fn op() -> impl Strategy<Value = Op> {
    let window = 0u8..4;
    let maybe = prop::option::of(0u8..4);
    prop_oneof![
        (0u8..3, maybe.clone()).prop_map(|(thread, window)| Op::Open(thread, window)),
        Just(Op::Close),
        Just(Op::Disowned),
        Just(Op::Empty),
        (format(), any::<bool>(), any::<bool>()).prop_map(|(format, delayed, again)| Op::Place(format, delayed, again)),
        format().prop_map(Op::Keep),
        prop::option::of(format()).prop_map(Op::Render),
        maybe.prop_map(Op::Viewer),
        Just(Op::Notice),
        Just(Op::Disown),
        window.clone().prop_map(Op::Forget),
        (0u8..3, prop::collection::vec(window.clone(), 0..3)).prop_map(|(thread, windows)| Op::Quit(thread, windows)),
        window.clone().prop_map(Op::Listen),
        window.prop_map(Op::Ignore),
    ]
}

/// 順に数え上げた形式。
fn listed(board: &Model) -> Vec<Format> {
    let mut found = Vec::new();
    let mut after = Format(0);
    while let Some(next) = board.following(after) {
        found.push(next);
        after = next;
        assert!(found.len() <= 64, "形式の数え上げが終わらない");
    }
    found
}

/// 持っている手の番号 (1 から)。
fn held(block: PlacedBlock) -> u32 {
    block.within(Process(1)).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn every_block_comes_back_once(ops in prop::collection::vec(op(), 0..60)) {
        let mut board = Model::default();
        let mut next = 0u32;
        let mut live = BTreeSet::new();
        let mut listeners: Vec<u8> = Vec::new();
        let mut opened: Option<(u8, Option<u8>)> = None;
        for op in ops {
            let sequence = board.sequence();
            match op {
                Op::Open(thread, window) => {
                    let free = may_open(opened.map(|(by, at)| (by == thread, at)), window);
                    prop_assert_eq!(free, opened.is_none_or(|held| held == (thread, window)));
                    prop_assert_eq!(board.open(thread, window), free);
                    if free {
                        opened = Some((thread, window));
                    }
                }
                Op::Close => {
                    let text = [TextFormat::Ansi, TextFormat::Oem, TextFormat::Wide].map(|kind| board.data(kind.format()).is_some());
                    let told = board.close();
                    opened = None;
                    if told.is_some() && text.contains(&true) {
                        for kind in [TextFormat::Ansi, TextFormat::Oem, TextFormat::Wide] {
                            prop_assert!(board.data(kind.format()).is_some());
                        }
                        prop_assert!(board.data(CF_LOCALE).is_some());
                    }
                    if let Some(notice) = told {
                        check(&notice, &board, &listeners)?;
                    }
                }
                Op::Disowned => board.disowned(),
                Op::Empty => {
                    let freed: Vec<u32> = board.empty().into_iter().map(held).collect();
                    for handle in &freed {
                        prop_assert!(live.remove(handle), "二度返した手 {}", handle);
                    }
                    prop_assert!(live.is_empty(), "返さなかった手 {:?}", live);
                    prop_assert_eq!(board.count(), 0);
                    prop_assert_eq!(board.owner(), opened.and_then(|(_, window)| window));
                    prop_assert_eq!(board.sequence(), sequence.wrapping_add(1));
                }
                Op::Place(format, delayed, again) => {
                    let format = Format(format);
                    let data = if delayed {
                        Data::Delayed
                    } else {
                        // 別の形式に置いてある手をもう一度置くか、新しい手。
                        let shared = listed(&board).into_iter().find_map(|other| match board.data(other) {
                            Some(Data::Placed(block)) if again => Some(block),
                            _ => None,
                        });
                        Data::Placed(shared.unwrap_or_else(|| {
                            next = next.wrapping_add(1);
                            live.insert(next);
                            PlacedBlock::new(Process(1), next)
                        }))
                    };
                    if let Some(old) = board.place(format, data) {
                        prop_assert!(live.remove(&held(old)), "二度返した手");
                    }
                    prop_assert_eq!(board.data(format), Some(data));
                }
                Op::Keep(format) => {
                    let format = Format(format);
                    if board.data(format) == Some(Data::Made) {
                        next = next.wrapping_add(1);
                        live.insert(next);
                        board.keep(format, PlacedBlock::new(Process(1), next));
                    }
                }
                Op::Render(format) => board.render(format.map(Format)),
                Op::Viewer(window) => {
                    let before = board.viewer();
                    prop_assert_eq!(board.set_viewer(window), before);
                    prop_assert_eq!(board.viewer(), window);
                }
                Op::Notice => {
                    let notice = board.notice();
                    check(&notice, &board, &listeners)?;
                }
                Op::Disown => {
                    let told = board.disown();
                    prop_assert_eq!(board.owner(), None);
                    for format in listed(&board) {
                        prop_assert_ne!(board.data(format), Some(Data::Delayed));
                    }
                    if let Some(notice) = told {
                        check(&notice, &board, &listeners)?;
                    }
                }
                Op::Forget(window) => {
                    board.forget(window);
                    listeners.retain(|&listener| listener != window);
                    if opened.is_some_and(|(_, at)| at == Some(window)) {
                        opened = None;
                    }
                    prop_assert!(!board.holds(window));
                    prop_assert_ne!(board.viewer(), Some(window));
                }
                Op::Quit(thread, windows) => {
                    board.quit(thread, &windows);
                    listeners.retain(|listener| !windows.contains(listener));
                    if opened.is_some_and(|(by, at)| by == thread || at.is_some_and(|at| windows.contains(&at))) {
                        opened = None;
                    }
                    prop_assert!(!board.opened_by(thread));
                    for window in windows {
                        prop_assert!(!board.holds(window));
                        prop_assert_ne!(board.viewer(), Some(window));
                    }
                }
                Op::Listen(window) => {
                    let new = !listeners.contains(&window);
                    prop_assert_eq!(board.listen(window), new);
                    if new {
                        listeners.push(window);
                    }
                }
                Op::Ignore(window) => {
                    prop_assert_eq!(board.ignore(window), listeners.contains(&window));
                    listeners.retain(|&listener| listener != window);
                }
            }
            // 通し番号は戻らない。
            prop_assert!(board.sequence().wrapping_sub(sequence) <= 8);
            for thread in 0..3 {
                prop_assert_eq!(board.opened_by(thread), opened.is_some_and(|(by, _)| by == thread));
            }
            prop_assert_eq!(board.open_window(), opened.and_then(|(_, window)| window));
            let formats = listed(&board);
            prop_assert_eq!(u32::try_from(formats.len()).unwrap(), board.count());
            prop_assert_eq!(formats.iter().map(|format| format.0).collect::<BTreeSet<_>>().len(), formats.len());
        }
        for handle in board.empty().into_iter().map(held) {
            prop_assert!(live.remove(&handle));
        }
        prop_assert!(live.is_empty(), "返さなかった手 {:?}", live);
    }

    #[test]
    fn text_formats_and_their_sources(number in prop_oneof![0u32..20, any::<u32>()], ansi in any::<bool>(), oem in any::<bool>(), wide in any::<bool>()) {
        let kinds = [(TextFormat::Ansi, ansi), (TextFormat::Oem, oem), (TextFormat::Wide, wide)];
        prop_assert_eq!(TextFormat::of(Format(number)), kinds.iter().map(|&(kind, _)| kind).find(|kind| kind.format() == Format(number)));
        let present = Texts { ansi, oem, wide };
        let missing = missing_texts(present);
        for ((kind, here), added) in kinds.into_iter().zip(missing) {
            prop_assert_eq!(added, ((ansi || oem || wide) && !here).then_some(kind));
            match source(kind, present) {
                Some(found) => prop_assert!(found.to == kind && found.from != kind && kinds.iter().any(|&(from, here)| from == found.from && here)),
                None => prop_assert!(kinds.iter().all(|&(other, here)| other == kind || !here)),
            }
        }
    }

    #[test]
    fn the_last_character_is_cleared(bytes in prop::collection::vec(any::<u8>(), 0..8), pick in 0usize..3) {
        let kind = [TextFormat::Ansi, TextFormat::Oem, TextFormat::Wide][pick];
        let mut got = bytes.clone();
        terminate(&mut got, kind);
        let start = bytes.len().saturating_sub(kind.unit());
        for (at, (&before, &after)) in bytes.iter().zip(&got).enumerate() {
            prop_assert_eq!(after, if at >= start { 0 } else { before });
        }
        prop_assert_eq!(got.len(), bytes.len());
    }
}

/// 知らせは、今の見る窓・持ち主・後に足した順の知らせる窓・形式の数。
fn check(notice: &Notice<u8>, board: &Model, listeners: &[u8]) -> Result<(), TestCaseError> {
    prop_assert_eq!(notice.viewer, board.viewer());
    prop_assert_eq!(notice.owner, board.owner());
    prop_assert_eq!(&notice.listeners, &listeners.iter().rev().copied().collect::<Vec<_>>());
    prop_assert_eq!(notice.count, board.count());
    Ok(())
}
