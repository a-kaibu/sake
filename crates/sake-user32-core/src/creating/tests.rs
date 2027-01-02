use super::{After, CreateStep, Parentage, SizeMove, after, owner_of, parentage};
use crate::cases::User32Case;
use crate::testing::{numbered_thread, windows_in};
use crate::window::{DESKTOP, Family, Life};
use proptest::prelude::*;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;

/// 手続きの答えを並びから返して、作成を終わりか断りまで進めたときに送るメッセージ。
fn sent(first: CreateStep, size_move: SizeMove, results: &[u32]) -> (Vec<CreateStep>, After) {
    let mut step = first;
    let mut order = vec![first];
    let mut answers = results.iter().copied().chain(core::iter::repeat(1));
    loop {
        let result = answers.next().absent(Absent::PastEnd, 1);
        match after(step, result, size_move) {
            After::Send(next) => {
                order.push(next);
                step = next;
            }
            end @ (After::Refused | After::Finished) => return (order, end),
        }
    }
}

proptest! {
    #[test]
    fn creation_sends_the_windows_order_until_a_refusal(overlapped: bool, popup: bool, results in proptest::collection::vec(prop_oneof![Just(0_u32), Just(u32::MAX), any::<u32>()], 0..6)) {
        use CreateStep::{Create, MinMax, Move, NcCalcSize, NcCreate, Size};
        let size_move = if popup { SizeMove::Sent } else { SizeMove::Pending };
        let (first, before) = if overlapped { (MinMax, 1) } else { (NcCreate, 0) };
        let mut full = if overlapped { vec![MinMax] } else { Vec::new() };
        full.extend([NcCreate, NcCalcSize, Create]);
        if popup {
            full.extend([Size, Move]);
        }
        // WM_NCCREATE が 0 か WM_CREATE が -1 を返せば、そこで断る。
        let answer = |index: usize| results.get(index).copied().absent(Absent::PastEnd, 1);
        let nc_refused = answer(before) == 0;
        let create_refused = !nc_refused && answer(before.saturating_add(2)) == u32::MAX;
        let (order, end) = sent(first, size_move, &results);
        let kept = if nc_refused { before.saturating_add(1) } else if create_refused { before.saturating_add(3) } else { full.len() };
        prop_assert_eq!(Some(order.as_slice()), full.get(..kept));
        prop_assert_eq!(end, if nc_refused || create_refused { After::Refused } else { After::Finished });
    }

    #[test]
    fn only_a_desktop_overlapped_window_ignores_its_parent(parent in prop_oneof![Just(0_u32), Just(DESKTOP), 1_u32..], style: u32) {
        let unparented = parent == 0 || parent == DESKTOP && style >> 30 == 0;
        prop_assert_eq!(parentage(Hwnd(parent), style), if unparented { Parentage::Unparented } else { Parentage::Parented });
    }

    #[test]
    fn a_child_passes_ownership_to_its_top_window(depth in 0_u32..5, ask in 0_u32..5, thread in 1_u32..3) {
        let depth = depth.max(ask);
        let opened = (0..=depth).map(|level| {
            let family = match level.checked_sub(1) {
                Some(up) => Family::Child { parent: Hwnd(up), id: 0 },
                None => Family::Top,
            };
            (Hwnd(level), 1, family, Vec::new())
        });
        let mut windows = windows_in(opened);
        for level in 0..=depth {
            if let Some(window) = windows.get_mut(Hwnd(level)) {
                window.life = Life::Alive;
            }
        }
        let Some(caller) = numbered_thread(thread) else { return Ok(()) };
        let wanted = if thread == 1 { Ok(Hwnd(0)) } else { Err(User32Case::OtherThreadOwner) };
        prop_assert_eq!(owner_of(&windows, caller, Hwnd(ask)), wanted);
        prop_assert_eq!(owner_of(&windows, caller, Hwnd(9)), Err(User32Case::MissingOwner));
        if let Some(top) = windows.get_mut(Hwnd(0)) {
            top.life = Life::Destroying;
        }
        let dying = if thread == 1 { User32Case::OwnerNotAlive } else { User32Case::OtherThreadOwner };
        prop_assert_eq!(owner_of(&windows, caller, Hwnd(ask)), Err(dying));
    }
}
