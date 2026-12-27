//! ゲームの流れの GIF から WICDecodeMetadataCacheOnDemand のデコーダーを作るときの、読み手を調べた後の流れの呼び順。
//!
//! Windows の読み手は 4096 バイトの窓を通して最初の絵までの塊をたどる。塊ごとに、流れの位置を聞き、塊の始まりへ移り、元の位置へ
//! 戻る。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use core::ops::Range;

use sake_save::Save;

use super::{Answer, Ask};

pub mod animation;
pub mod pixels;
#[cfg(test)]
mod tests;

/// 窓の大きさ。
const WINDOW: u32 = 4096;
/// 画面の見出しの長さ。
const SCREEN: u32 = 13;
/// 絵の記述子の、区切りを除いた長さ。
const DESCRIPTOR: u64 = 9;
/// 図形の制御の中身の長さ。
const CONTROL: u32 = 4;
/// 文字の拡張で、塊の始まりから読む長さ。
const TEXT: u32 = 19;
/// 実機で窓の切れ目にかかる形を測った、アプリの拡張の一つ目の小塊の長さ。
const APPLICATION: u8 = 11;
/// 絵の区切り。画素の小塊を飛ばすときの種類にも使う。
const IMAGE: u8 = 0x2c;
/// 画面の見出しが短いときの答え (WINCODEC_ERR_STREAMREAD)。
const STREAM_READ: u32 = 0x8898_2f72;

/// 読み終えた最初の絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Found {
    /// 画面の見出しと全体のパレット。
    #[save(1)]
    pub screen: Vec<u8>,
    /// 絵の前の図形の制御の中身。
    #[save(2)]
    pub control: Option<[u8; 4]>,
    /// 区切りを除いた絵の記述子。
    #[save(3)]
    pub descriptor: [u8; 9],
    /// 絵ごとのパレット。無ければ空。
    #[save(4)]
    pub local: Vec<u8>,
    /// LZW の符号の大きさ。
    #[save(5)]
    pub code: u8,
    /// 絵の区切りの位置。
    #[save(6)]
    pub at: u64,
    /// 読み手が持っている窓の先頭の位置。
    #[save(7)]
    pub from: u64,
    /// 読み手が持っている窓。
    #[save(8)]
    pub window: Vec<u8>,
}

impl Found {
    /// 画素の小塊が始まる位置。
    ///
    /// # 契約
    /// - 後: 区切り、記述子、絵ごとのパレット、符号の大きさの次 @test(sake_windowscodecs_core::incoming::gif::tests::the_first_picture_is_reported)
    #[must_use]
    pub fn data(&self) -> u64 {
        let palette = match u64::try_from(self.local.len()) {
            Ok(len) => len,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        };
        self.at.saturating_add(11).saturating_add(palette)
    }
}

/// 読み手が持つ窓と、流れの位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 窓の先頭の位置。
    #[save(1)]
    pub from: u64,
    /// 窓。
    #[save(2)]
    pub window: Vec<u8>,
    /// 流れの位置。
    #[save(3)]
    pub position: u64,
    /// ここより前のバイトは使い終えた。
    #[save(4)]
    pub used: u64,
}

impl Held {
    /// 位置 `at` を、読み直さずに窓の続きから読めるか。
    ///
    /// # 契約
    /// - 後: 使い終えた所より後で、窓の中か窓の終わり @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub fn reaches(&self, at: u64) -> bool {
        let end = self.from.saturating_add(wide(self.window.len()));
        self.used <= at && self.from <= at && at <= end
    }
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 絵の後で、ファイルの終わりの印を見た。
    Ended,
    /// 最初の絵まで読んだ。
    Found(Found),
    /// 流れを返してこの HRESULT で断る。
    Failed(u32),
    /// 呼び順を測っていない形。
    Unmeasured,
}

/// 塊の中で、窓に要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Want {
    /// 塊の区切り。
    #[save(1)]
    Introducer,
    /// 拡張の種類。
    #[save(2)]
    Label,
    /// 小塊の長さ。
    #[save(3)]
    Length {
        /// 長さの位置。
        #[save(1)]
        at: u64,
        /// 拡張の種類。
        #[save(2)]
        label: u8,
    },
    /// アプリの拡張の一つ目の小塊の中身。
    #[save(4)]
    Name {
        /// 長さの位置。
        #[save(1)]
        at: u64,
    },
    /// 図形の制御の終わりの 0。
    #[save(5)]
    Terminator,
    /// 絵の記述子。
    #[save(6)]
    Descriptor,
    /// 絵の LZW の符号の大きさ。
    #[save(7)]
    CodeSize,
}

/// 位置を聞いて塊へ移って戻る間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Inside {
    /// 何もしない。次は `next` の塊。
    #[save(1)]
    Skip {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 文字の拡張の中身を流れから読む。次は `next` の塊。
    #[save(2)]
    Text {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 図形の制御の中身を読む。
    #[save(3)]
    Control,
    /// 絵の記述子を読む。
    #[save(4)]
    Image,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 先頭へ移った。
    #[save(1)]
    Start,
    /// 位置を聞いた。
    #[save(2)]
    Before,
    /// 初めの窓を読んだ。
    #[save(3)]
    Head,
    /// 窓の後で位置を聞いた。
    #[save(4)]
    After,
    /// 先頭へ戻した。
    #[save(5)]
    Zero,
    /// 大きさを聞いた。
    #[save(6)]
    Sized,
    /// 窓の終わりへ移った。
    #[save(7)]
    End,
    /// 画面の見出しを読む前に位置を聞いた。
    #[save(8)]
    Keep,
    /// 見出しのために先頭へ移った。
    #[save(9)]
    Top,
    /// 画面の見出しを読んだ。
    #[save(10)]
    Screen,
    /// 元の位置へ戻した。`failed` があれば断る。
    #[save(11)]
    Restore {
        /// 見出しの読みの失敗。
        #[save(1)]
        failed: Option<u32>,
    },
    /// 窓を読み直す位置へ移った。
    #[save(12)]
    Seek(#[save(1)] Want),
    /// 窓を読み直した。
    #[save(13)]
    Fill(#[save(1)] Want),
    /// 窓の残りに読み足した。
    #[save(14)]
    Gather(#[save(1)] Want),
    /// 塊の始まりへ行く前に位置を聞いた。
    #[save(15)]
    Here(#[save(1)] Inside),
    /// 塊の始まりへ移った。
    #[save(16)]
    Visit(#[save(1)] Inside),
    /// 文字の拡張の前に位置を聞いた。
    #[save(17)]
    TextPlace(#[save(1)] Inside),
    /// 文字の拡張を読んだ。
    #[save(18)]
    TextRead(#[save(1)] Inside),
    /// 文字の拡張の始まりへ戻した。
    #[save(19)]
    TextBack(#[save(1)] Inside),
    /// 元の位置へ戻した。
    #[save(20)]
    Return(#[save(1)] Inside),
    /// 図形の制御の前に位置を聞いた。
    #[save(21)]
    ControlPlace,
    /// 図形の制御の中身へ移った。
    #[save(22)]
    ControlSeek,
    /// 図形の制御の中身を読んだ。
    #[save(23)]
    ControlRead,
    /// 図形の制御の前の位置へ戻した。
    #[save(24)]
    ControlBack,
}

/// 流れをたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 流れの位置。
    #[save(2)]
    position: u64,
    /// 戻る位置。
    #[save(3)]
    saved: u64,
    /// 窓の先頭の位置。
    #[save(4)]
    from: u64,
    /// 窓。
    #[save(5)]
    window: Vec<u8>,
    /// 画面の見出しと全体のパレット。
    #[save(6)]
    screen: Vec<u8>,
    /// 今の塊の区切りの位置。
    #[save(7)]
    block: u64,
    /// 図形の制御の中身。
    #[save(8)]
    control: Option<[u8; 4]>,
    /// 絵の記述子。
    #[save(9)]
    descriptor: [u8; 9],
    /// 最初の絵より後をたどっている。
    #[save(10, absent = false)]
    skipping: bool,
}

/// 失敗の HRESULT か。
///
/// # 契約
/// - 後: 上の 1 ビット @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 全体のパレットの長さ。
///
/// # 契約
/// - 後: 旗が無ければ 0、あれば 2 の (下 3 ビット + 1) 乗の色の 3 バイトずつ @test(sake_windowscodecs_core::incoming::gif::tests::the_palette_size_follows_the_flags)
const fn palette(flags: u8) -> u32 {
    if flags & 0x80 == 0 { 0 } else { 6_u32 << (flags & 7) }
}

/// 長さを位置の長さにする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
fn wide(len: usize) -> u64 {
    match u64::try_from(len) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => u64::MAX,
    }
}

/// 位置 `from` から始まる窓 `window` の、位置の範囲 `range`。
///
/// # 契約
/// - 拒む: 窓に足りなければ `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
fn span(window: &[u8], from: u64, range: Range<u64>) -> Option<&[u8]> {
    let start = usize::try_from(range.start.checked_sub(from)?).ok()?;
    let end = usize::try_from(range.end.checked_sub(from)?).ok()?;
    window.get(start..end)
}

impl Walk {
    /// たどり始め。最初の呼び出しは流れの先頭への移動。
    ///
    /// # 契約
    /// - 後: 先頭への移動 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    #[must_use]
    pub const fn new() -> (Self, Ask) {
        let walk = Self { stage: Stage::Start, position: 0, saved: 0, from: 0, window: Vec::new(), screen: Vec::new(), block: 0, control: None, descriptor: [0; 9], skipping: false };
        (walk, Ask::Go { at: 0 })
    }

    /// 読み手の窓 `held` から、位置 `data` の画素を飛ばして次の絵へ向かう。窓が使えなければ、そこへ移って読み直す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    fn onwards(screen: Vec<u8>, held: Held, data: u64) -> (Self, Step) {
        let (mut walk, Ask::Go { .. } | Ask::Here | Ask::Read { .. } | Ask::Back { .. } | Ask::Stat | Ask::Release | Ask::Query { .. } | Ask::AddRef) = Self::new();
        walk.screen = screen;
        walk.skipping = true;
        if held.reaches(data) {
            walk.from = held.from;
            walk.window = held.window;
            walk.position = held.position;
        } else {
            walk.from = data;
            walk.position = u64::MAX;
        }
        let step = walk.look(Want::Length { at: data, label: IMAGE });
        (walk, step)
    }

    /// 直前の呼び出しの答え `answer` を受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows) @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
    pub fn step(&mut self, answer: &Answer) -> Step {
        let stage = self.stage;
        if failed(answer.result) {
            return self.refused(stage, answer.result);
        }
        match stage {
            Stage::Start | Stage::Before | Stage::Head | Stage::After | Stage::Zero | Stage::Sized | Stage::End => self.prepared(stage, answer),
            Stage::Keep | Stage::Top | Stage::Screen => self.headed(stage, answer),
            Stage::Restore { failed: Some(result) } => Step::Failed(result),
            Stage::Restore { failed: None } => {
                self.position = self.saved;
                self.begin()
            }
            Stage::Seek(want) => {
                self.position = self.wanted(want);
                self.ask(Stage::Fill(want), Ask::Read { len: WINDOW })
            }
            Stage::Fill(want) => self.filled(want, answer),
            Stage::Gather(want) => self.gathered(want, answer),
            Stage::Here(inside) => {
                self.saved = answer.value;
                self.ask(Stage::Visit(inside), Ask::Go { at: self.block })
            }
            Stage::Visit(inside) => self.arrived(inside),
            Stage::TextPlace(inside) => self.ask(Stage::TextRead(inside), Ask::Read { len: TEXT }),
            Stage::TextRead(inside) => {
                self.advance(answer);
                self.ask(Stage::TextBack(inside), Ask::Back { at: self.block })
            }
            Stage::TextBack(inside) => {
                self.position = self.block;
                self.ask(Stage::Return(inside), Ask::Go { at: self.saved })
            }
            Stage::Return(inside) => {
                self.position = self.saved;
                self.visited(inside)
            }
            Stage::ControlPlace | Stage::ControlSeek | Stage::ControlRead | Stage::ControlBack => self.controlled(stage, answer),
        }
    }

    /// 呼び出しが `result` で失敗した後。図形の制御の中身を読む呼び出しの失敗は、Windows では無視される。
    ///
    /// # 契約
    /// - 後: 断りか、無視して進む呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn refused(&mut self, stage: Stage, result: u32) -> Step {
        match stage {
            Stage::ControlRead => self.restore_control(),
            Stage::ControlPlace | Stage::ControlSeek | Stage::ControlBack => self.skipped_control(),
            Stage::Screen => self.ask(Stage::Restore { failed: Some(result) }, Ask::Back { at: self.saved }),
            Stage::Start
            | Stage::Before
            | Stage::Head
            | Stage::After
            | Stage::Zero
            | Stage::Sized
            | Stage::End
            | Stage::Keep
            | Stage::Top
            | Stage::Restore { .. }
            | Stage::Seek(_)
            | Stage::Fill(_)
            | Stage::Gather(_)
            | Stage::Here(_)
            | Stage::Visit(_)
            | Stage::TextPlace(_)
            | Stage::TextRead(_)
            | Stage::TextBack(_)
            | Stage::Return(_) => Step::Failed(result),
        }
    }

    /// 初めの窓を読んで大きさを聞き、読んだ終わりへ戻すまで。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn prepared(&mut self, stage: Stage, answer: &Answer) -> Step {
        match stage {
            Stage::Start => {
                self.position = 0;
                self.ask(Stage::Before, Ask::Here)
            }
            Stage::Before => self.ask(Stage::Head, Ask::Read { len: WINDOW }),
            Stage::Head => {
                self.window.clone_from(&answer.bytes);
                self.from = 0;
                self.advance(answer);
                self.ask(Stage::After, Ask::Here)
            }
            Stage::After => {
                self.saved = answer.value;
                self.ask(Stage::Zero, Ask::Go { at: 0 })
            }
            Stage::Zero => {
                self.position = 0;
                self.ask(Stage::Sized, Ask::Stat)
            }
            Stage::Sized => self.ask(Stage::End, Ask::Go { at: self.saved }),
            Stage::End => {
                self.position = self.saved;
                self.ask(Stage::Keep, Ask::Here)
            }
            Stage::Keep
            | Stage::Top
            | Stage::Screen
            | Stage::Restore { .. }
            | Stage::Seek(_)
            | Stage::Fill(_)
            | Stage::Gather(_)
            | Stage::Here(_)
            | Stage::Visit(_)
            | Stage::TextPlace(_)
            | Stage::TextRead(_)
            | Stage::TextBack(_)
            | Stage::Return(_)
            | Stage::ControlPlace
            | Stage::ControlSeek
            | Stage::ControlRead
            | Stage::ControlBack => Step::Unmeasured,
        }
    }

    /// 画面の見出しを読み直す間。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows) @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
    fn headed(&mut self, stage: Stage, answer: &Answer) -> Step {
        if stage == Stage::Keep {
            self.saved = answer.value;
            return self.ask(Stage::Top, Ask::Back { at: 0 });
        }
        if stage == Stage::Top {
            self.position = 0;
            return self.ask(Stage::Screen, Ask::Read { len: SCREEN });
        }
        self.advance(answer);
        let whole = u32::try_from(answer.bytes.len()) == Ok(SCREEN);
        let failed = if whole { None } else { Some(STREAM_READ) };
        self.ask(Stage::Restore { failed }, Ask::Back { at: self.saved })
    }

    /// 窓を読み直した後。
    ///
    /// # 契約
    /// - 拒む: 要るバイトが読めなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn filled(&mut self, want: Want, answer: &Answer) -> Step {
        self.from = self.wanted(want);
        self.window.clone_from(&answer.bytes);
        self.advance(answer);
        if self.byte(self.from).is_none() {
            return Step::Unmeasured;
        }
        self.look(want)
    }

    /// 窓の残りに読み足した後。
    ///
    /// # 契約
    /// - 拒む: 要るバイトが揃わなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn gathered(&mut self, want: Want, answer: &Answer) -> Step {
        self.window.extend_from_slice(&answer.bytes);
        self.advance(answer);
        if self.from.saturating_add(self.held()) < self.wanted_end(want) {
            return Step::Unmeasured;
        }
        self.look(want)
    }

    /// 塊の始まりへ移った後。
    ///
    /// # 契約
    /// - 後: 文字の拡張は読み、ほかは戻る @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    const fn arrived(&mut self, inside: Inside) -> Step {
        self.position = self.block;
        match inside {
            Inside::Text { .. } => self.ask(Stage::TextPlace(inside), Ask::Here),
            Inside::Skip { .. } | Inside::Control | Inside::Image => self.ask(Stage::Return(inside), Ask::Go { at: self.saved }),
        }
    }

    /// 図形の制御の中身を読む呼び出しの答えの後。
    ///
    /// # 契約
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn controlled(&mut self, stage: Stage, answer: &Answer) -> Step {
        let data = self.block.saturating_add(3);
        if stage == Stage::ControlPlace {
            self.saved = answer.value;
            if data == self.position {
                return self.ask(Stage::ControlRead, Ask::Read { len: CONTROL });
            }
            return self.ask(Stage::ControlSeek, Ask::Back { at: data });
        }
        if stage == Stage::ControlSeek {
            self.position = data;
            return self.ask(Stage::ControlRead, Ask::Read { len: CONTROL });
        }
        if stage == Stage::ControlRead {
            self.advance(answer);
            self.control = answer.bytes.first_chunk().copied();
            return self.restore_control();
        }
        self.position = self.saved;
        self.skipped_control()
    }

    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Step {
        self.stage = stage;
        Step::Ask(ask)
    }

    /// 読みの答えだけ流れの位置を進める。
    ///
    /// # 契約
    /// - 後: 読めた長さを足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn advance(&mut self, answer: &Answer) {
        let read = match u64::try_from(answer.bytes.len()) {
            Ok(read) => read,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        };
        self.position = self.position.saturating_add(read);
    }

    /// 窓に持つバイト数。
    ///
    /// # 契約
    /// - 後: 窓の長さ @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn held(&self) -> u64 {
        match u64::try_from(self.window.len()) {
            Ok(held) => held,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        }
    }

    /// 窓の中の `at` のバイト。
    ///
    /// # 契約
    /// - 拒む: 窓の外は `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn byte(&self, at: u64) -> Option<u8> {
        let inside = usize::try_from(at.checked_sub(self.from)?).ok()?;
        self.window.get(inside).copied()
    }

    /// 窓の `at` から `len` バイト。
    ///
    /// # 契約
    /// - 拒む: 窓に足りなければ `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn bytes(&self, at: u64, len: u64) -> Option<&[u8]> {
        span(&self.window, self.from, at..at.checked_add(len)?)
    }

    /// 要るものの始まりの位置。
    ///
    /// # 契約
    /// - 後: 塊の区切りからの決まった所か、小塊の位置 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    const fn wanted(&self, want: Want) -> u64 {
        match want {
            Want::Introducer => self.block,
            Want::Label | Want::Descriptor => self.block.saturating_add(1),
            Want::Length { at, label: _ } => at,
            Want::Name { at } => at.saturating_add(1),
            Want::Terminator => self.block.saturating_add(7),
            Want::CodeSize => self.block.saturating_add(10),
        }
    }

    /// 要るものの終わりの位置。
    ///
    /// # 契約
    /// - 後: 記述子は 9 バイト、アプリの名前は 11 バイト、ほかは 1 バイト @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    const fn wanted_end(&self, want: Want) -> u64 {
        let len = match want {
            Want::Descriptor => DESCRIPTOR,
            Want::Name { .. } => 11,
            Want::Introducer | Want::Label | Want::Length { .. } | Want::Terminator | Want::CodeSize => 1,
        };
        self.wanted(want).saturating_add(len)
    }

    /// 最初の塊へ進む。
    ///
    /// # 契約
    /// - 後: 最初の塊の区切り @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn begin(&mut self) -> Step {
        let Some(&flags) = self.window.get(10) else { return Step::Unmeasured };
        let Ok(len) = usize::try_from(SCREEN.saturating_add(palette(flags))) else { return Step::Unmeasured };
        let Some(screen) = self.window.get(..len) else { return Step::Unmeasured };
        self.screen = screen.to_vec();
        self.enter(u64::from(SCREEN.saturating_add(palette(flags))))
    }

    /// 位置 `block` の塊へ進む。
    ///
    /// # 契約
    /// - 後: 区切りを見るか、読み足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn enter(&mut self, block: u64) -> Step {
        self.block = block;
        self.look(Want::Introducer)
    }

    /// 要るものが窓にあれば先へ進み、無ければ読み足す。記述子とアプリの名前は、窓の残りを前に詰めて残りを読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 流れの呼び出しか、読み終え @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn look(&mut self, want: Want) -> Step {
        let at = self.wanted(want);
        match want {
            Want::Descriptor | Want::Name { .. } => {
                let end = self.from.saturating_add(self.held());
                let needed = self.wanted_end(want);
                if end < needed && end >= at {
                    return self.gather(want, at, end);
                }
            }
            Want::Introducer | Want::Label | Want::Length { .. } | Want::Terminator | Want::CodeSize => {}
        }
        if self.byte(at).is_none() {
            if at == self.position {
                return self.ask(Stage::Fill(want), Ask::Read { len: WINDOW });
            }
            return self.ask(Stage::Seek(want), Ask::Go { at });
        }
        self.found(want, at)
    }

    /// 窓の `at` から `end` までを前に詰めて、残りを読み足す。
    ///
    /// # 契約
    /// - 後: 窓の残りを引いた大きさの読み @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn gather(&mut self, want: Want, at: u64, end: u64) -> Step {
        let Some(rest) = self.bytes(at, end.saturating_sub(at)) else { return Step::Unmeasured };
        let rest = rest.to_vec();
        let Ok(kept) = u32::try_from(rest.len()) else { return Step::Unmeasured };
        self.window = rest;
        self.from = at;
        if self.position != end {
            return Step::Unmeasured;
        }
        self.ask(Stage::Gather(want), Ask::Read { len: WINDOW.saturating_sub(kept) })
    }

    /// 窓にある要るものを見て、次にする。
    ///
    /// # 契約
    /// - 後: 次の要るものか、塊を見る呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn found(&mut self, want: Want, at: u64) -> Step {
        let Some(byte) = self.byte(at) else { return Step::Unmeasured };
        match want {
            Want::Introducer => match byte {
                0x3b if self.skipping => Step::Ended,
                0x21 => self.look(Want::Label),
                0x2c => self.ask(Stage::Here(Inside::Image), Ask::Here),
                _ => Step::Unmeasured,
            },
            Want::Label => match byte {
                0xf9 => self.ask(Stage::Here(Inside::Control), Ask::Here),
                label => self.look(Want::Length { at: self.block.saturating_add(2), label }),
            },
            Want::Length { at, label } => self.lengthened(at, label, byte),
            Want::Name { at } => {
                let next = at.saturating_add(12);
                self.look(Want::Length { at: next, label: 0xff })
            }
            Want::Terminator => {
                if byte != 0 {
                    return Step::Unmeasured;
                }
                self.enter(at.saturating_add(1))
            }
            Want::Descriptor => {
                let Some(descriptor) = self.bytes(at, DESCRIPTOR).and_then(<[u8]>::first_chunk).copied() else {
                    return Step::Unmeasured;
                };
                self.descriptor = descriptor;
                self.described()
            }
            Want::CodeSize => self.opened(),
        }
    }

    /// 小塊の長さを読んだ後。
    ///
    /// # 契約
    /// - 拒む: アプリの一つ目の小塊が 11 バイトでなく窓の切れ目にかかる形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の小塊か、塊を見る呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn lengthened(&mut self, at: u64, label: u8, len: u8) -> Step {
        let next = at.saturating_add(1).saturating_add(u64::from(len));
        if len == 0 {
            return match label {
                // コメントとアプリの拡張と文字の拡張は塊を見る。ほかの種類は飛ばすだけ。
                0xfe | 0xff => self.ask(Stage::Here(Inside::Skip { next }), Ask::Here),
                0x01 => self.ask(Stage::Here(Inside::Text { next }), Ask::Here),
                _ => self.enter(next),
            };
        }
        if label == 0xff && at == self.block.saturating_add(2) {
            if len == APPLICATION {
                return self.look(Want::Name { at });
            }
            if self.bytes(at, next.saturating_sub(at)).is_none() {
                return Step::Unmeasured;
            }
        }
        self.look(Want::Length { at: next, label })
    }

    /// 塊を見て元の位置へ戻った後。
    ///
    /// # 契約
    /// - 後: 次の塊、図形の制御の残り、絵の記述子のどれか @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn visited(&mut self, inside: Inside) -> Step {
        match inside {
            Inside::Skip { next } | Inside::Text { next } => self.enter(next),
            Inside::Control => self.ask(Stage::ControlPlace, Ask::Here),
            Inside::Image => self.look(Want::Descriptor),
        }
    }

    /// 図形の制御の中身を読んだ後、元の位置へ戻す。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    const fn restore_control(&mut self) -> Step {
        self.ask(Stage::ControlBack, Ask::Back { at: self.saved })
    }

    /// 図形の制御の中身の後、終わりの 0 を見る。
    ///
    /// # 契約
    /// - 後: 終わりの 0 を見るか、読み足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn skipped_control(&mut self) -> Step {
        self.look(Want::Terminator)
    }

    /// 絵の記述子を読んだ後。パレットの無い絵は符号の大きさを見る。
    ///
    /// # 契約
    /// - 拒む: 全体のパレットと符号の大きさが窓の切れ目にかかる形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 読み終え、または符号の大きさの読み足し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn described(&mut self) -> Step {
        let [_, _, _, _, _, _, _, _, flags] = self.descriptor;
        let local = palette(flags);
        if local == 0 {
            return self.look(Want::CodeSize);
        }
        let code = self.block.saturating_add(10).saturating_add(u64::from(local));
        if self.byte(code).is_none() {
            return Step::Unmeasured;
        }
        self.opened()
    }

    /// 読み終えた絵。
    ///
    /// # 契約
    /// - 後: 見出しと制御と記述子と位置 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    fn opened(&mut self) -> Step {
        let [_, _, _, _, _, _, _, _, flags] = self.descriptor;
        let local = u64::from(palette(flags));
        let table = self.block.saturating_add(10);
        let Some(colours) = self.bytes(table, local).map(<[u8]>::to_vec) else { return Step::Unmeasured };
        let Some(code) = self.byte(table.saturating_add(local)) else { return Step::Unmeasured };
        Step::Found(Found {
            screen: core::mem::take(&mut self.screen),
            control: self.control,
            descriptor: self.descriptor,
            local: colours,
            code,
            at: self.block,
            from: self.from,
            window: core::mem::take(&mut self.window),
        })
    }
}
