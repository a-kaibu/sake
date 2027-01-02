//! レジストリの関数の試験で共に使う、一つのプロセスの模型。

use sake_winapi::word::Word;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::{Handles, key::MAXIMUM_ALLOWED};
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Hkey, Options, Reserved, ValueType, Capacity};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SecurityIn};

use crate::create::reg_create_key_ex;
use crate::get::Expanding;
use crate::keys::{Ansi, HKEY_CURRENT_USER, Keys, Wide};
use crate::machine::Processor;
use crate::tree::Registry;
use crate::values::reg_set_value_ex;

/// 名前を置く所。
pub(crate) const NAME: Va = Va::new(0x100);
/// 中身を置く所。
pub(crate) const DATA: Va = Va::new(0x500);
/// 答えのハンドルか種類を受け取る所。
pub(crate) const OUT: Va = Va::new(0x40);
/// 答えの大きさを受け取る所。
pub(crate) const SIZE: Va = Va::new(0x44);
/// NULL。
pub(crate) const NULL: Va = Va::new(0);
/// HKEY_CURRENT_USER。
pub(crate) const USER: Hkey = Hkey(HKEY_CURRENT_USER);
/// 使わない所のバイト。
pub(crate) const UNTOUCHED: u32 = 0xCCCC_CCCC;

/// 試験の CPU。
pub(crate) const PROCESSOR: Processor = Processor { vendor: [0x6b61_7331; 3], name: [0; 48], hertz: 2_000_000_000 };

/// 一つのプロセス。
pub(crate) struct Machine {
    pub(crate) heap: SoleHeap,
    pub(crate) registry: Registry,
    pub(crate) handles: Handles,
    pub(crate) now: u64,
}

impl Machine {
    pub(crate) fn new() -> Self {
        Self { heap: SoleHeap::new(), registry: Registry::default(), handles: Handles::default(), now: 1 }
    }

    /// 関数が借りるもの。
    pub(crate) fn keys(&mut self) -> Keys<'_> {
        Keys { guest: self.heap.guest(), registry: &mut self.registry, handles: &mut self.handles, now: self.now, word: Word::Narrow, processor: PROCESSOR, code_page: CodePage::Western }
    }

    /// 番地 `at` の 32 ビットの値。
    pub(crate) fn word(&mut self, at: Va) -> u32 {
        let [value] = self.heap.guest().words(at).unwrap();
        value
    }

    /// 番地 `at` に 32 ビットの値を置く。
    pub(crate) fn set(&mut self, at: Va, value: u32) {
        self.heap.guest().write_words(at, &[value]).unwrap();
    }

    /// 文字列 `text` を版 `chars` の文字で `at` に置く。終わりの 0 を含むバイトの数。
    pub(crate) fn spell(&mut self, chars: Encoding, at: Va, text: &str) -> u32 {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = match chars {
            Encoding::Ansi => units.iter().map(|unit| u8::try_from(*unit).unwrap()).collect(),
            Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
        };
        self.heap.guest().write(at, &bytes).unwrap();
        u32::try_from(bytes.len()).unwrap()
    }

    /// 中身を全て知っている、会社のキー。
    pub(crate) fn base(&mut self) -> Hkey {
        self.create(USER, "Software\\Maker", MAXIMUM_ALLOWED).0
    }

    /// キー `under` の下の `name` を権利 `access` で作るか開いたハンドルと、作ったか。
    pub(crate) fn create(&mut self, under: Hkey, name: &str, access: u32) -> (Hkey, u32) {
        self.spell(Encoding::Ansi, NAME, name);
        let args = (under, NAME, Reserved(0), NULL, Options(0), AccessMask(access), SecurityIn::narrow(NULL), HandleOut::narrow(OUT), SIZE);
        assert_eq!(reg_create_key_ex::<Ansi>(self.keys(), args).unwrap().value, 0);
        (Hkey(self.word(OUT)), self.word(SIZE))
    }

    /// キー `key` に種類 `kind` の文字列の値を書く。
    pub(crate) fn store(&mut self, key: Hkey, name: &str, (kind, text): (u32, &str)) -> u32 {
        self.spell(Encoding::Wide, NAME, name);
        let size = self.spell(Encoding::Wide, DATA, text);
        reg_set_value_ex::<Wide>(self.keys(), (key, NAME, Reserved(0), ValueType(kind), DATA, Capacity(size))).unwrap().value
    }
}

impl Expanding for &mut Machine {
    fn keys(&mut self) -> Keys<'_> {
        Machine::keys(self)
    }

    fn expanded(&mut self, text: &[u16]) -> Result<Vec<u16>, sake_winapi::step::Halt> {
        Ok([text, text].concat())
    }
}
