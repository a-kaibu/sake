use sake_ordered::BTreeMap as Memory;

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{ClipboardFormat, Handle, Hwnd};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::chain::{ChangeClipboardChain, CloseClipboard, EmptyClipboard, SetClipboardViewer};
use super::data::{GetClipboardData, SetClipboardData, Setting};
use super::{Block, Clip, ClipAsk, ClipReply, NOT_OPEN, WM_CHANGECBCHAIN};
use crate::clipboard::{Board, Process};
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};
use crate::windows::Windows;

const HEAD: Hwnd = Hwnd(2);
const NEXT: Hwnd = Hwnd(4);
const BLOCK: u32 = 0x1000;

fn clip<'a>(board: &'a mut Board<kome::ThreadId, Hwnd>, windows: &'a Windows, memory: &'a mut Memory<u32, u8>) -> Clip<'a> {
    Clip { board, windows, strays: no_strays(), thread: thread_of(1), process: Process(1), machine: CodePage::Western, guest: guest_of(memory) }
}

proptest! {
    /// 開いていなければ、閉じる・空にする・置く・取るは ERROR_CLIPBOARD_NOT_OPEN。
    #[test]
    fn a_closed_clipboard_refuses(format in 0_u32..64) {
        let windows = windows_of(&[]);
        let mut board = Board::default();
        let mut memory = memory_at(BLOCK, &[]);
        let not_open = |value| Step::Done(Answer::fail(NOT_OPEN, value));
        let closed = CloseClipboard::start(clip(&mut board, &windows, &mut memory), ());
        let refused = matches!(closed, Ok(Step::Done(answer)) if answer == Answer::fail(NOT_OPEN, FALSE));
        prop_assert!(refused);
        let emptied = EmptyClipboard::start(clip(&mut board, &windows, &mut memory), ());
        let refused = matches!(emptied, Ok(Step::Done(answer)) if answer == Answer::fail(NOT_OPEN, FALSE));
        prop_assert!(refused);
        prop_assert_eq!(SetClipboardData::start(clip(&mut board, &windows, &mut memory), (ClipboardFormat(format), Handle(0))), Ok(not_open(0)));
        prop_assert_eq!(GetClipboardData::start(clip(&mut board, &windows, &mut memory), (ClipboardFormat(format),)), Ok(Step::Done(Answer::fail(NOT_OPEN, 0))));
    }

    /// 置いた文字のブロックは最後の字を 0 にして、そのまま取れる。
    #[test]
    fn text_put_on_the_clipboard_is_terminated_and_read_back(text in proptest::collection::vec(1_u8..0x7F, 2..16), moveable in any::<bool>()) {
        let windows = windows_of(&[(HEAD, 1)]);
        let mut board = Board::default();
        prop_assert!(board.open(thread_of(1), Some(HEAD)));
        let mut memory = memory_at(BLOCK, &[]);
        let format = ClipboardFormat(1);
        let handle = Handle(0x2000);
        let read = SetClipboardData::start(clip(&mut board, &windows, &mut memory), (format, handle));
        let Ok(Step::Ask(ClipAsk::Read { .. }, next @ Setting::Read { .. })) = read else { return Err(TestCaseError::fail("読まない")) };
        let asked = SetClipboardData::resume(clip(&mut board, &windows, &mut memory), next, ClipReply::Block(Block { at: BLOCK, bytes: text.clone() }));
        let Ok(Step::Ask(ClipAsk::Moveable { .. }, next)) = asked else { return Err(TestCaseError::fail("動かせるか尋ねない")) };
        let done = SetClipboardData::resume(clip(&mut board, &windows, &mut memory), next, ClipReply::Moveable(moveable));
        let expected = if moveable { Answer::fail(sake_winapi::error::WinError::SUCCESS, handle.0) } else { Answer::new(handle.0) };
        prop_assert_eq!(done, Ok(Step::Done(expected)));
        let mut terminated = text.clone();
        if let Some(last) = terminated.last_mut() {
            *last = 0;
        }
        for (at, byte) in (BLOCK..).zip(terminated) {
            prop_assert_eq!(memory.get(&at).copied(), Some(byte));
        }
        let got = GetClipboardData::start(clip(&mut board, &windows, &mut memory), (format,));
        let same = matches!(got, Ok(Step::Done(answer)) if answer.value == handle.0);
        prop_assert!(same);
    }

    /// 見る窓を外すと次が頭になり、頭でない窓は頭へ WM_CHANGECBCHAIN を送る。
    #[test]
    fn leaving_the_chain_moves_the_head_or_tells_it(head_leaves in any::<bool>()) {
        let windows = windows_of(&[(HEAD, 1), (NEXT, 1)]);
        let mut board = Board::default();
        let mut memory = memory_at(BLOCK, &[]);
        let joined = SetClipboardViewer::start(clip(&mut board, &windows, &mut memory), (HEAD,));
        let sends = matches!(joined, Ok(Step::Ask(ClipAsk::Send { to: HEAD, .. }, _)));
        prop_assert!(sends);
        let removed = if head_leaves { HEAD } else { NEXT };
        let left = ChangeClipboardChain::start(clip(&mut board, &windows, &mut memory), (removed, NEXT));
        if head_leaves {
            let gone = matches!(left, Ok(Step::Done(answer)) if answer.value == TRUE);
            prop_assert!(gone);
            prop_assert_eq!(board.viewer(), Some(NEXT));
        } else {
            let tells = matches!(left, Ok(Step::Ask(ClipAsk::Send { to: HEAD, message: WM_CHANGECBCHAIN, wparam, lparam }, _)) if wparam == NEXT.0 && lparam == NEXT.0);
            prop_assert!(tells);
        }
    }

    /// 別のスレッドの持ち主には空にする知らせを送れない。
    #[test]
    fn a_strangers_owner_is_not_told(other in 2_u32..5) {
        let windows = windows_of(&[(HEAD, other), (NEXT, 1)]);
        let mut board = Board::default();
        let mut memory = memory_at(BLOCK, &[]);
        prop_assert!(board.open(thread_of(other), Some(HEAD)));
        prop_assert!(board.empty().is_empty());
        prop_assert!(board.close().is_some());
        prop_assert!(board.open(thread_of(1), Some(NEXT)));
        let emptied = EmptyClipboard::start(clip(&mut board, &windows, &mut memory), ());
        let refused = matches!(emptied, Err(Halt::Refused(_)));
        prop_assert!(refused);
    }
}
