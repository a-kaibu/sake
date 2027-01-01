//! 性質の試験の模型: 記憶域の木とヒープを持つ一つのプロセス。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::memory::heaps::global::Contents;
use sake_ordered::BTreeMap;
use sake_pe::Resources;
use sake_text::Wtf8;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;
use sake_winfiles::arranging::Arranging;
use sake_winfiles::searching::sole::SoleTree;

use super::{Known, Shell, Window};
use crate::com::Interface;
use crate::extract::calls::Extracted;

/// 引数の文字列を置く番地 (ヒープの後ろ)。
pub(crate) const TEXT: u32 = 0x6000;
/// 出力先の番地。
pub(crate) const OUT: u32 = 0x7000;
/// 模型のデスクトップのウィンドウ。
pub(crate) const DESKTOP: u32 = 0x1_0010;
/// 模型の実行ファイルのパス。
pub(crate) const PROGRAM: &str = "C:\\app\\program.exe";

/// 一つのプロセス。
pub(crate) struct Alone {
    /// 記憶域の木と、メモリとヒープ。
    pub tree: SoleTree<SoleHeap>,
    known: Known,
    word: Word,
    /// COM を初期化したか。
    pub com: bool,
    /// 空けていない COM の区画。
    pub made: Vec<u32>,
    /// 在るウィンドウ。
    pub windows: Vec<u32>,
    /// 動かせるブロック (ハンドルと中身)。
    pub blocks: BTreeMap<u32, Contents>,
    /// 実行ファイルを読み込んだ番地と資源の表。
    pub resources: Option<(u32, Resources)>,
    /// 作ったアイコン。ハンドルは並びの番号に 1 を足した数。
    pub icons: Vec<Extracted>,
}

impl Alone {
    /// 記憶域が空のもの。
    pub(crate) fn new(word: Word) -> Self {
        Alone { tree: SoleTree::new(SoleHeap::new()), known: Known::default(), word, com: true, made: Vec::new(), windows: Vec::new(), blocks: BTreeMap::new(), resources: None, icons: Vec::new() }
    }

    /// `at` に `bytes` を置く。
    pub(crate) fn put(&mut self, at: u32, bytes: &[u8]) -> Va {
        self.tree.process.memory.guest().write(Va::new(at), bytes).unwrap();
        Va::new(at)
    }

    /// `at` に 0 で終わる UTF-16 の `text` を置く。
    pub(crate) fn put_wide(&mut self, at: u32, text: &str) -> Va {
        let mut bytes = Vec::new();
        for unit in text.encode_utf16().chain([0]) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        self.put(at, &bytes)
    }

    /// `at` の 32 ビットの語。
    pub(crate) fn number(&mut self, at: u32) -> u32 {
        let [word] = self.tree.process.memory.guest().words(Va::new(at)).unwrap();
        word
    }

    /// `at` の 0 で終わる UTF-16。
    pub(crate) fn wide(&mut self, at: u32) -> String {
        let units = self.tree.process.memory.guest().wide_string(Va::new(at), 0x400).unwrap().unwrap();
        String::from(Wtf8::from_units(&units).as_str().unwrap())
    }

    /// `at` の 0 で終わるバイト列。
    pub(crate) fn narrow(&mut self, at: u32) -> String {
        String::from_utf8(self.tree.process.memory.guest().c_string(Va::new(at), 0x400).unwrap().unwrap()).unwrap()
    }

    /// 取って放していないブロックの数。
    pub(crate) fn held(&self) -> usize {
        self.tree.process.memory.blocks.len()
    }
}

impl Shell for Alone {
    fn files(&mut self) -> &mut dyn Arranging {
        &mut self.tree
    }

    fn heap(&mut self) -> &mut dyn Blocks {
        &mut self.tree.process.memory
    }

    fn known(&mut self) -> &mut Known {
        &mut self.known
    }

    fn word(&self) -> Word {
        self.word
    }

    fn exe_path(&self) -> Vec<u16> {
        PROGRAM.encode_utf16().collect()
    }

    fn com_ready(&mut self) -> bool {
        self.com
    }

    fn window(&mut self, hwnd: Hwnd) -> Window {
        match hwnd.0 {
            DESKTOP => Window::Desktop,
            other if self.windows.contains(&other) => Window::Alive,
            _ => Window::Absent,
        }
    }

    fn code_page(&self) -> CodePage {
        CodePage::Japanese
    }

    fn block(&mut self, handle: Handle) -> Result<Contents, Halt> {
        self.blocks.get(&handle.0).copied().ok_or(Halt::Refused(Kernel32Case::NotGlobalBlock.into()))
    }

    fn free_block(&mut self, handle: Handle) -> Result<(), Halt> {
        self.blocks.remove(&handle.0).map(|_| ()).ok_or(Halt::Refused(Kernel32Case::NotGlobalBlock.into()))
    }

    fn create(&mut self, _: Interface) -> Result<u32, Halt> {
        let mut pointer = 0x10_0000_u32;
        while self.made.contains(&pointer) {
            pointer = pointer.saturating_add(4);
        }
        self.made.push(pointer);
        Ok(pointer)
    }

    fn discard(&mut self, pointer: u32) -> Result<(), Halt> {
        let place = self.made.iter().position(|made| *made == pointer).unwrap();
        self.made.remove(place);
        Ok(())
    }

    fn own_resources(&self) -> Option<(u32, Resources)> {
        self.resources.clone()
    }

    fn extracted(&mut self, icon: Extracted) -> Option<u32> {
        self.icons.push(icon);
        u32::try_from(self.icons.len()).ok()
    }
}
