//! 自前の AppKit の頁: `NSApplication` のメソッドの機械語と、そのデータ (クラス、一つだけのアプリと知らせのオブジェクト、
//! デリゲートに送るセレクタの名前)。
//!
//! `run` と `terminate:` は、ホストに次に送るメッセージを聞いて `objc_msgSend` で送ることをくり返す。ホストは受け手を RDI、
//! セレクタを RSI、引数を RDX に置いて RAX に 1 を返し、送るものが無ければ RAX に 0 を返す。

use sake_num::len64;

use crate::appkit::Notice;
use crate::libsystem::PAGE;
use crate::objc::Definition;
use crate::objc::library::{Call, Code, Root, named};

/// AppKit のインストール名。
pub const APPKIT: &[u8] = b"/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit";

/// `NSApplication` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Application {
    /// `+sharedApplication`
    Shared,
    /// `-setActivationPolicy:`
    SetActivationPolicy,
    /// `-setDelegate:`
    SetDelegate,
    /// `-run` が次に送るものを聞く。
    Run,
    /// `-terminate:` が次に送るものを聞く。
    Terminate,
}

/// ほかのライブラリから使う番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Imports {
    /// `NSObject` のクラス。
    pub object: Root,
    /// `objc_msgSend`。
    pub send: Send,
    /// C の `exit`。
    pub exit: Exit,
}

/// `objc_msgSend` の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send(pub u64);

/// C の `exit` の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit(pub u64);

/// クラスの構造体の大きさ。
const STRUCT: usize = 40;
/// データの頁の中の位置: クラスとメタクラス、空のキャッシュ、オブジェクト。
const APPLICATION: usize = 0;
const APPLICATION_META: usize = APPLICATION + STRUCT;
const NOTIFICATION: usize = APPLICATION_META + STRUCT;
const NOTIFICATION_META: usize = NOTIFICATION + STRUCT;
const CACHE: usize = NOTIFICATION_META + STRUCT;
const SHARED: usize = CACHE + 16;
const NOTE: usize = SHARED + 8;
const NAMES: usize = NOTE + 8;

/// デリゲートに送るセレクタ。
const NOTICES: [(Notice, &[u8]); 3] = [
    (Notice::WillFinishLaunching, b"applicationWillFinishLaunching:"),
    (Notice::DidFinishLaunching, b"applicationDidFinishLaunching:"),
    (Notice::WillTerminate, b"applicationWillTerminate:"),
];

/// AppKit の頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppKit {
    /// コードの頁のバイト列。
    pub code: Vec<u8>,
    /// データの頁のバイト列。
    pub data: Vec<u8>,
    /// 取り込める名前と、番地。
    pub symbols: Vec<(&'static [u8], u64)>,
    /// 登録するクラス (`NSApplication` と `NSNotification`)。
    pub classes: [Definition; 2],
    /// 一つだけのアプリのオブジェクト。
    pub shared: u64,
    /// デリゲートに渡す知らせのオブジェクト。
    pub note: u64,
    /// 知らせのセレクタと、その番地。
    pub selectors: [(Notice, &'static [u8], u64); 3],
}

impl AppKit {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この頁にある名前なら番地 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    ///
    /// 篩型で絞らない: どの名前でも (無ければ None)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }
}

/// 次に送るものを `call` で聞いて `send` で送ることをくり返し、`tail` を行う関数。
fn drive(code: &mut Code, call: Application, send: Send, tail: impl FnOnce(&mut Code)) -> u64 {
    code.each(
        Call::App(call),
        |code| {
            code.call(send.0);
            // mov rdx, rax (答えを次に聞くときに渡す)
            code.put(&[0x48, 0x89, 0xC2]);
        },
        tail,
    )
}

/// `base` に置く AppKit。
///
/// # 契約
/// - 後: 取り込める名前と、`NSObject` の下の `NSApplication` と `NSNotification` @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
///
/// 篩型で絞らない: どの番地でも (番地は 2^64 で回る)
#[must_use]
pub fn appkit(base: u64, imports: Imports) -> AppKit {
    let mut code = Code { bytes: Vec::new(), base };
    let place = |offset: usize| base.wrapping_add(len64(PAGE)).wrapping_add(len64(offset));
    let shared = code.ask(Call::App(Application::Shared));
    let policy = code.ask(Call::App(Application::SetActivationPolicy));
    let delegate = code.ask(Call::App(Application::SetDelegate));
    let run = drive(&mut code, Application::Run, imports.send, |_| {});
    let terminate = drive(&mut code, Application::Terminate, imports.send, |code| {
        // xor edi, edi
        code.put(&[0x31, 0xFF]);
        code.call(imports.exit.0);
    });
    let mut data = Vec::new();
    // クラス: isa はメタクラス。上のクラスは表 (`classes`) で決めるので、ここでは 0
    for meta in [place(APPLICATION_META), place(APPLICATION_META), place(NOTIFICATION_META), place(APPLICATION_META)] {
        for word in [meta, 0, place(CACHE), 0, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
    }
    data.resize(SHARED, 0);
    data.extend_from_slice(&place(APPLICATION).to_le_bytes());
    data.extend_from_slice(&place(NOTIFICATION).to_le_bytes());
    data.resize(NAMES, 0);
    let selectors = NOTICES.map(|(notice, name)| {
        let at = place(data.len());
        data.extend_from_slice(name);
        data.push(0);
        (notice, name, at)
    });
    let class = |name: &[u8], at: usize, meta: usize| Definition { at: place(at), meta: place(meta), superclass: Some(imports.object.0), name: name.to_vec(), instance_start: 8, instance_size: 8, ..Definition::default() };
    let application = Definition {
        methods: vec![
            (b"setActivationPolicy:".to_vec(), policy),
            (b"setDelegate:".to_vec(), delegate),
            (b"run".to_vec(), run),
            (b"terminate:".to_vec(), terminate),
        ],
        class_methods: vec![(b"sharedApplication".to_vec(), shared)],
        ..class(b"NSApplication", APPLICATION, APPLICATION_META)
    };
    let symbols: Vec<(&'static [u8], u64)> = vec![
        (b"_OBJC_CLASS_$_NSApplication", place(APPLICATION)),
        (b"_OBJC_METACLASS_$_NSApplication", place(APPLICATION_META)),
    ];
    let classes = [application, class(b"NSNotification", NOTIFICATION, NOTIFICATION_META)];
    AppKit { code: code.bytes, data, symbols, classes, shared: place(SHARED), note: place(NOTE), selectors }
}

#[cfg(test)]
mod tests;
