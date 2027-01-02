//! プロパティシートの入口と手続きを、ウィンドウとヒープの模型に当てる。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hwnd, MessageNumber, Ansi};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Export, Next, Open, PropertySheet, Request, SheetProc, Sheets, Target, Told};
use crate::outside::Library;
use crate::sheet::calls::SheetPage;
use crate::sheet::{Duties, PSP_USECALLBACK, template};

const SHEET: u32 = 0x10;
const DIALOG: u32 = 0x20;
/// 始めのページのハンドル (写しは 8 バイト後)。
const HANDLE: u32 = 0x400;
const HEADER: u32 = 0x100;
const TEMPLATE: u32 = 0x800;
/// guest/sheetpage.c のページのひな形の様式。
const PAGE_GIVEN: u32 = 0x4800_0044;
const LIST: u32 = 0x900;
const COOKIE: u32 = 0xA00;
/// ページの写しの呼び返し。
const PAGE_CALLBACK: u32 = 0x7000;
const HEAP: u32 = 0x1000;
const END: u32 = 0x4000;

#[derive(Default)]
struct World {
    memory: BTreeMap<u32, u8>,
    pages: BTreeMap<u32, SheetPage>,
    sheets: BTreeMap<u32, Open>,
    blocks: Vec<u32>,
    next: u32,
    calls: Vec<Export>,
}

impl World {
    fn new() -> Self {
        let mut world = Self::default();
        for at in 0..END {
            world.memory.insert(at, 0);
        }
        let copy = HANDLE.saturating_add(8);
        // PROPSHEETHEADER: PSH_USECALLBACK、ページ一つ。
        world.set(HEADER, &[40, 0x100, 0, 1, 0, 0, 1, 0, LIST, 0x6000]);
        world.set(LIST, &[HANDLE]);
        world.set(copy, &[40, 0x89, 1, TEMPLATE, 0, 0, 0, 0x5000, PAGE_CALLBACK, 0]);
        world.set(TEMPLATE, &[PAGE_GIVEN]);
        world.set(COOKIE, &[1, 0, 0x6000, copy, LIST, 1, 0]);
        let kept = Some(Duties { flags: PSP_USECALLBACK, callback: PAGE_CALLBACK, references: 0 });
        world.pages.insert(HANDLE, SheetPage { texts: vec![0x3000, 0x3010], kept });
        world
    }

    fn set(&mut self, at: u32, words: &[u32]) {
        for (at, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
            self.memory.insert(at, byte);
        }
    }

    fn told(&mut self, request: Request) -> Told {
        match request {
            Request::Call { free, target, args } => {
                self.give_back(&free);
                let value = match target {
                    Target::Export(export) => {
                        self.calls.push(export);
                        // モーダルの箱は、手続きに WM_INITDIALOG を届けてから、閉じて WM_DESTROY を届けて戻る。
                        if matches!(export, Export::DialogBox { .. }) {
                            let cookie = args.last().copied().unwrap();
                            self.send(0x0110, 0, cookie).unwrap();
                            self.send(0x0471, 3, 0).unwrap();
                            self.send(0x0002, 0, 0).unwrap();
                        }
                        // ボタンの WM_GETDLGCODE は DLGC_DEFPUSHBUTTON、ページへの知らせは 0 (続ける) を答える。
                        let code = export == Export::Send && args.get(1) == Some(&0x0087);
                        if matches!(export, Export::CreateDialog { .. }) { DIALOG } else if code { 0x10 } else { u32::from(export != Export::Send) }
                    }
                    Target::Guest(_) => 1,
                };
                Told::Value(value)
            }
            Request::Allocate { free, bytes } => {
                self.give_back(&free);
                let block = HEAP.saturating_add(self.next);
                self.next = self.next.saturating_add(u32::try_from(bytes.len()).unwrap().saturating_add(8));
                for (at, byte) in (block..).zip(bytes) {
                    self.memory.insert(at, byte);
                }
                self.blocks.push(block);
                Told::Value(block)
            }
            Request::Free(free) => {
                self.give_back(&free);
                Told::Done
            }
            Request::Procedure => Told::Value(0x5000),
            Request::SetError(_) => Told::Done,
        }
    }

    fn give_back(&mut self, free: &[(u32, &'static str)]) {
        for (block, _) in free {
            self.blocks.retain(|held| held != block);
        }
    }

    fn state<'a>(memory: &'a mut BTreeMap<u32, u8>, pages: &'a mut BTreeMap<u32, SheetPage>, sheets: &'a mut BTreeMap<u32, Open>) -> Sheets<'a> {
        Sheets { guest: Guest::sole(memory), pages, sheets }
    }

    fn drive(&mut self, mut step: Step<Request, Next>) -> Result<u32, Halt> {
        loop {
            match step {
                Step::Done(done) => return Ok((0..END).find(|value| done == Answer::new(*value)).unwrap()),
                Step::Ask(request, next) => {
                    let told = self.told(request);
                    step = SheetProc::resume(Self::state(&mut self.memory, &mut self.pages, &mut self.sheets), next, told)?;
                }
            }
        }
    }

    fn send(&mut self, message: u32, wparam: u32, lparam: u32) -> Result<u32, Halt> {
        let args = (Hwnd(SHEET), MessageNumber(message), MessageWparam(u64::from(wparam)), MessageLparam(u64::from(lparam)));
        let step = SheetProc::start(Self::state(&mut self.memory, &mut self.pages, &mut self.sheets), args)?;
        self.drive(step)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn exports_of_sakeuser32_are_the_two_of_its_own(pick in 0usize..6, encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let export = [Export::SetWindowText { encoding }, Export::DialogBox { encoding }, Export::CreateDialog { encoding }, Export::SendItem { encoding }, Export::FinishDialog, Export::EraseAgain][pick];
        prop_assert_eq!(export.library() == Library::Sakeuser32, matches!(export.name(), "FinishDialog" | "EraseAgain"));
        if !matches!(export, Export::FinishDialog | Export::EraseAgain) {
            prop_assert_eq!(export.name().ends_with('W'), encoding == Encoding::Wide);
        }
    }

    #[test]
    fn the_entry_releases_the_page_and_every_block(kept in any::<bool>()) {
        let mut world = World::new();
        // 書き換えた様式のひな形を渡しても同じ。
        world.set(TEMPLATE, &[if kept { template::page_style(PAGE_GIVEN) } else { PAGE_GIVEN }]);
        let step = PropertySheet::<Ansi>::start(World::state(&mut world.memory, &mut world.pages, &mut world.sheets), (Va::new(HEADER),)).unwrap();
        // DialogBoxIndirectParamA の答えは 1。
        prop_assert_eq!(world.drive(step).unwrap(), 1);
        prop_assert!(world.sheets.is_empty());
        prop_assert!(world.pages.is_empty());
        prop_assert_eq!(world.blocks.len(), 0);
        prop_assert_eq!(world.calls.first(), Some(&Export::DialogBox { encoding: Encoding::Ansi }));
        prop_assert_eq!(world.calls.last(), Some(&Export::FinishDialog));
    }

    #[test]
    fn opening_and_accepting_a_sheet_frees_every_block(cancel in any::<bool>()) {
        let mut world = World::new();
        prop_assert_eq!(world.send(0x0110, 0, COOKIE).unwrap(), 0);
        prop_assert_eq!(world.sheets.get(&SHEET).map(|open| open.page), Some(DIALOG));
        prop_assert_eq!(world.blocks.len(), 0);
        world.calls.clear();
        let message = if cancel { 5 } else { 3 };
        prop_assert_eq!(world.send(0x0471, message, 0).unwrap(), 0);
        // 覚えは、閉じた後に入口がページを解き終えてから捨てる。
        prop_assert_eq!(world.send(0x0002, 0, 0).unwrap(), 0);
        prop_assert!(world.sheets.contains_key(&SHEET));
        prop_assert_eq!(world.blocks.len(), 0);
        prop_assert_eq!(world.calls.last(), Some(&Export::FinishDialog));
    }
}
