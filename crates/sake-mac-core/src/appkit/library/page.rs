//! AppKit のデータの頁のうち、クラスの構造体の後に置くもの: 一つだけのオブジェクト、定数の文字列、送るセレクタの名前。

use super::constants::{self, Placed};
use super::Class;
use crate::appkit::Notice;

/// クラスの構造体の大きさ。
pub(super) const STRUCT: usize = 40;
/// データの頁の中の位置: クラスとメタクラスの組、空のキャッシュ、二つのオブジェクト、`NSApp`、セレクタの名前。
pub(super) const CACHE: usize = Class::ALL.len() * 2 * STRUCT;
pub(super) const SHARED: usize = CACHE + 16;
pub(super) const NOTE: usize = SHARED + 8;
pub(super) const APP: usize = NOTE + 8;
pub(super) const MANAGER: usize = APP + 8;
pub(super) const LOOP: usize = MANAGER + 8;
/// 取り込む定数の文字列を指す変数と、その定数の文字列。
pub(super) const CONSTANTS: usize = LOOP + 8;
pub(super) const CONSTANT_STRINGS: usize = CONSTANTS + constants::TAKEN.len() * 8;
const NAMES: usize = CONSTANT_STRINGS + constants::TAKEN.len() * 32;

/// `performClose:` が送るセレクタ。
const SHOULD_CLOSE: &[u8] = b"windowShouldClose:";
/// 色のパネルで色を選んだときに送るセレクタ。
const CHANGE_COLOR: &[u8] = b"changeColor:";
/// フォントのパネルで書体を選んだときに送るセレクタ。
const CHANGE_FONT: &[u8] = b"changeFont:";

/// 送るセレクタ。
const NOTICES: [(Notice, &[u8]); 5] = [
    (Notice::WillFinishLaunching, b"applicationWillFinishLaunching:"),
    (Notice::DidFinishLaunching, b"applicationDidFinishLaunching:"),
    (Notice::AskAfterLastWindow, b"applicationShouldTerminateAfterLastWindowClosed:"),
    (Notice::Terminate, b"terminate:"),
    (Notice::WillTerminate, b"applicationWillTerminate:"),
];

/// [`fill`] が置いたものの番地。
pub(super) struct Filled {
    /// 取り込める変数の名前と番地。
    pub(super) symbols: Vec<(&'static [u8], u64)>,
    /// 実行ループのモードの定数の文字列。
    pub(super) modes: [u64; 2],
    /// 送るセレクタと、その番地。
    pub(super) selectors: [(Notice, &'static [u8], u64); 5],
    /// `windowShouldClose:` のセレクタの番地。
    pub(super) should_close: u64,
    /// `changeColor:` のセレクタの番地。
    pub(super) change_color: u64,
    /// `changeFont:` のセレクタの番地。
    pub(super) change_font: u64,
}

/// クラスの構造体を置いた `data` の続きを置く。`isa` はクラスの番地。
pub(super) fn fill(data: &mut Vec<u8>, placed: Placed, isa: impl Fn(Class) -> u64) -> Filled {
    let place = |offset: usize| placed.base.wrapping_add(sake_num::len64(offset));
    data.resize(SHARED, 0);
    for class in [Class::Application, Class::Notification] {
        data.extend_from_slice(&isa(class).to_le_bytes());
    }
    // (`NSApp` は `sharedApplication` までは nil)
    data.resize(MANAGER, 0);
    data.extend_from_slice(&isa(Class::FontManager).to_le_bytes());
    data.extend_from_slice(&isa(Class::RunLoop).to_le_bytes());
    data.resize(NAMES, 0);
    let written = constants::write(data, placed);
    let mut symbols = written.symbols;
    symbols.push((b"_NSApp".as_slice(), place(APP)));
    let selectors = NOTICES.map(|(notice, name)| {
        let here = place(data.len());
        data.extend_from_slice(name);
        data.push(0);
        (notice, name, here)
    });
    let should_close = place(data.len());
    data.extend_from_slice(SHOULD_CLOSE);
    data.push(0);
    let change_color = place(data.len());
    data.extend_from_slice(CHANGE_COLOR);
    data.push(0);
    let change_font = place(data.len());
    data.extend_from_slice(CHANGE_FONT);
    data.push(0);
    Filled { symbols, modes: written.modes, selectors, should_close, change_color, change_font }
}
