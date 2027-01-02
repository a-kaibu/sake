//! エンコーダーと絵の方法の、殻への頼み、続き、借りる状態。

use sake_core::end::Broken;
use sake_image::Rect;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Step};
use sake_winapi::word::Word;

use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::decoder::state::Tap;
use crate::object::Object;
use sake_winapi::guest::Va;

use crate::refusal::Refusal;
use crate::source::Objects;

use super::{Container, Encoding, bag};
use super::sourcing::Job;

/// 初めて使うときにだけ最後のエラーを変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notice {
    /// エンコーダーを作った。
    Encoder,
    /// 絵を作った。
    Frame,
    /// 画素の形式を決めた。
    Format,
    /// PNG の行を書き始めた。
    Rows,
    /// 絵の設定を読み書きした。
    Option,
}

/// これまでに一度は使ったもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Noticed {
    encoder: bool,
    frame: bool,
    format: bool,
    rows: bool,
    option: bool,
}

impl Noticed {
    /// `notice` を初めて使うときに最後のエラーにする値。`listed` は部品の表を全て読んだか。
    ///
    /// # 契約
    /// - 後: 二度目からは `None`。エンコーダーと形式は、全てを読んだ後なら初めてでも `None`。絵は 0xCB。PNG の行と絵の設定の読み書きは、全てを読んだ後でも初めてなら 0
    ///   @test(sake::guests wicencpng::the_default_host_matches_windows) @test(sake::guests wicencbag::the_default_host_matches_windows) @test(sake_windowscodecs_core::encoder::calls::tests::only_the_first_use_changes_the_error)
    pub fn first(&mut self, notice: Notice, listed: bool) -> Option<WinError> {
        let (seen, value) = match notice {
            Notice::Encoder => (&mut self.encoder, (!listed).then_some(WinError::code::<0>())),
            Notice::Frame => (&mut self.frame, Some(WinError::code::<0xCB>())),
            Notice::Format => (&mut self.format, (!listed).then_some(WinError::code::<0>())),
            Notice::Rows => (&mut self.rows, Some(WinError::code::<0>())),
            Notice::Option => (&mut self.option, Some(WinError::code::<0>())),
        };
        if core::mem::replace(seen, true) { None } else { value }
    }
}

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 初めてなら最後のエラーを変える。
    Notice(Notice),
    /// `Container` の参照 1 のエンコーダーを作る。
    Encoder(Container),
    /// `encoder` の絵と、`bag` なら絵の設定の入れ物を作る。絵はエンコーダーの参照を一つ持つ。
    Frame {
        /// エンコーダー。
        encoder: u32,
        /// 設定の入れ物も作るか。
        bag: bool,
    },
    /// CoTaskMemAlloc の `0` バイトのブロック。
    Block(u32),
    /// 下限 `lower` の SAFEARRAY を作り、`bytes` を写す。
    Array {
        /// 要素の大きさ。
        element: u32,
        /// 下限。
        lower: i32,
        /// 要素を並べたバイト。
        bytes: Vec<u8>,
    },
    /// WIC の源 `source` の矩形の画素を、詰めた行で読む。
    Row {
        /// 源。
        source: u32,
        /// 読む矩形。
        rect: Rect,
    },
    /// 番地の流れを書き先にして、参照を一つ持つ。
    Attach {
        /// 流れ。
        stream: u32,
    },
    /// PNG の書き手が、今の位置へ `bytes` の全てを書く。失敗は STREAMWRITE。
    Append {
        /// 書き先。
        tap: Tap,
        /// 書くバイト。
        bytes: Vec<u8>,
    },
    /// JPEG の書き手が、今の位置へ `bytes` の全てを書く。失敗は [`Supplied::Lost`] で知らせる。
    Offer {
        /// 書き先。
        tap: Tap,
        /// 書くバイト。
        bytes: Vec<u8>,
    },
    /// `header` が空でなければ今の位置へ書き、位置を `at` にして `bytes` を書く。
    Emit {
        /// 書き先。
        tap: Tap,
        /// 見出し。
        header: Vec<u8>,
        /// 画素を書く位置。
        at: u64,
        /// 画素。
        bytes: Vec<u8>,
    },
}

/// [`Wanted`] の済み方。[`Wanted::Offer`] のほかの失敗は殻がそのまま答える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 済んだ。
    Done,
    /// [`Wanted::Offer`] のバイトを流れが受け取らなかった。
    Lost,
    /// 作った物のポインタ。
    Made(u32),
    /// 作った絵と、作ったなら入れ物のポインタ。
    Framed {
        /// 絵。
        frame: u32,
        /// 入れ物。
        bag: u32,
    },
    /// 持った流れ。
    Attached(Tap),
    /// 読んだ行。
    Row(Vec<u8>),
    /// 取ったブロック。
    Block(Option<u32>),
    /// 作った SAFEARRAY。作れなければ `None`。
    Array(Option<u32>),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// エンコーダーを作る。
    Making(Container, WordOut),
    /// 作ったエンコーダーを書く。
    Made(WordOut),
    /// 持った流れをエンコーダーの書き先にする。
    Attached(u32),
    /// 絵と入れ物を作る。
    Framing {
        /// エンコーダー。
        encoder: u32,
        /// 絵の出力先。
        frame: WordOut,
        /// 入れ物の出力先。
        bag: WordOut,
    },
    /// 作った絵と入れ物を書く。
    Framed {
        /// 絵の出力先。
        frame: WordOut,
        /// 入れ物の出力先。
        bag: WordOut,
    },
    /// 最後のエラーを変えた。続けて知らせるものがあれば、それを知らせる。
    Noticed(Option<Notice>),
    /// PNG の行を書き始めることを知らせた。
    Starting {
        /// エンコーダー。
        encoder: u32,
        /// 行の数。
        count: u32,
        /// 一行の間隔。
        stride: u32,
        /// 置き場の大きさ。
        size: u32,
        /// 置き場。
        pixels: Va,
    },
    /// 性質の名前のブロックを取った。
    Filling(bag::Filling),
    /// 絵の設定を読むことを知らせた。
    Reading(bag::Reading),
    /// 絵の設定を書くことを知らせた。
    Writing(bag::Writing),
    /// WriteSource の前に、源の全体を読んだ。
    Surveyed {
        /// 絵の書き手。
        this: u32,
        /// 源。
        source: u32,
        /// 呼び出しの矩形。
        rect: Va,
    },
    /// WriteSource の見出しを書いた。
    Headed(Job),
    /// WriteSource の行を読んだ。
    Read(Job),
    /// WriteSource の行を書いた。
    Sourced(Job),
    /// エンコーダーの Commit の残りを書いた。
    Closed(u32),
    /// 行を書いた。
    Wrote {
        /// エンコーダー。
        encoder: u32,
        /// 書いた行の数。
        lines: u32,
    },
}

/// エンコーダーと絵の方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// ゲストの幅。
    pub word: Word,
}

impl State<'_> {
    /// `this` のエンコーダー。
    pub(super) fn encoding(&mut self, this: u32) -> Result<&mut Encoding, Halt> {
        match self.objects.kind_mut(this) {
            Some(Object::Encoder(encoding)) => Ok(encoding),
            Some(_) | None => Err(foreign()),
        }
    }
}

/// 進む先。
pub(super) type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 頼みと違う答え。
pub(super) const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("エンコーダーの頼みと違う答えが届いた"))
}

/// 成功の一歩。
pub(super) const fn finished() -> Step<Wanted, Next> {
    Step::Done(Answer::new(0))
}

/// 引数を測っていない呼び方で止まる。
pub(super) fn unmeasured() -> Halt {
    Halt::Refused(WindowscodecsCase::EncoderArgument.into())
}

/// NULL を E_INVALIDARG にする。NULL でない引数は測っていない。
pub(super) fn only_null(addr: u32) -> Result<Answer, Halt> {
    if addr != 0 {
        return Err(unmeasured());
    }
    settled(Err(Stop::Refused(Refusal::InvalidArgument)))
}

/// 配列を写した方法の答え。Windows の写し (SafeArrayCopy) は最後のエラーを 0 にする。
///
/// # 契約
/// - 後: `arrays` なら答えが最後のエラーを 0 にする @test(sake::guests wicenctab::the_default_host_matches_windows) @test(a_copied_array_clears_the_last_error)
pub(crate) fn copied(answer: Result<Answer, Halt>, arrays: bool) -> Result<Answer, Halt> {
    answer.map(|answer| if arrays { Answer { error: Some(WinError::code::<0>()), ..answer } } else { answer })
}
