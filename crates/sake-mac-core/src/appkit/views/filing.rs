//! 開くパネルと保存のパネル (`NSOpenPanel`・`NSSavePanel`) の設定と、出ている間の状態。
//!
//! 題、押すボタン、名前の欄の見出し、初めの名前と、選べるものの初めの値は macOS 26 の記録 (docs/measured/mac-appkit.md)。
//! パネルを走らせた後の動きは実機で測れず、Apple の文書に従う (同じ文書に並べる)。

mod press;

/// `runModal` の答え (`NSModalResponseOK`・`NSModalResponseCancel`)。
const OK: u64 = 1;
const CANCEL: u64 = 0;

/// パネルの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// `NSOpenPanel`
    Open,
    /// `NSSavePanel`
    Save,
}

impl Purpose {
    /// 窓の題と、決めるボタンの題。
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Save => "Save",
        }
    }
}

/// 開くパネルで選べるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choosing {
    /// ファイル (`canChooseFiles`)。
    pub files: bool,
    /// ディレクトリ (`canChooseDirectories`)。
    pub directories: bool,
    /// 複数 (`allowsMultipleSelection`)。
    pub multiple: bool,
}

/// パネルのオブジェクトの設定と、最後に走らせて選んだもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filing {
    /// 種類。
    pub purpose: Purpose,
    /// 選べるもの。
    pub choosing: Choosing,
    /// `canCreateDirectories`
    pub can_create: bool,
    /// `allowedFileTypes` の拡張子 (UTF-8)。空なら何でも。
    pub types: Vec<Vec<u8>>,
    /// `directoryURL` の道。
    pub directory: Option<Vec<u8>>,
    /// `nameFieldStringValue`
    pub name: Vec<u16>,
    /// 決めた道。取り消したら空。
    pub chosen: Vec<Vec<u8>>,
}

impl Filing {
    /// 作ったばかりのパネル。
    ///
    /// # 契約
    /// - 後: 名前は `Untitled`、開くパネルはファイルを一つ選び、保存のパネルはディレクトリを作れる @test(sake-mac-core appkit::views::filing::tests::a_new_panel_is_as_on_macos)
    #[must_use]
    pub fn new(purpose: Purpose) -> Self {
        let save = matches!(purpose, Purpose::Save);
        let choosing = Choosing { files: !save, directories: false, multiple: false };
        Self { purpose, choosing, can_create: save, types: Vec::new(), directory: None, name: "Untitled".encode_utf16().collect(), chosen: Vec::new() }
    }
}

/// 一覧に出すもの一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 名前 (UTF-8)。
    pub name: Vec<u8>,
    /// ディレクトリか。
    pub directory: bool,
}

/// 一覧の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 画面の木の番号。
    pub serial: u32,
    /// 指すもの。
    pub entry: Entry,
    /// 選んでいる。
    pub picked: bool,
}

/// パネルの部品の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserParts {
    /// 窓 (パネルのオブジェクト)。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
    /// 保存のパネルの「Save As:」の見出しと名前の欄。
    pub naming: Option<[u64; 2]>,
    /// 上のディレクトリへ、取り消し、決める、のボタン。
    pub buttons: [u64; 3],
}

/// 同じ名前のファイルを置き換えるかの問いの部品の番地: 問いの文、取り消し、置き換える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asking(pub [u64; 3]);

/// ホストがすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// この道のディレクトリを読んで、一覧を入れ替える。
    Enter(Vec<u8>),
    /// パネルを閉じて、答え `response` を返す。
    Done {
        /// `NSModalResponse`
        response: u64,
        /// 決めた道。
        chosen: Vec<Vec<u8>>,
    },
    /// 置き換えるかを問う部品を作る。
    Ask,
}

/// 出ているパネル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Browser {
    /// 部品。
    pub parts: BrowserParts,
    /// 走らせたときの設定。
    pub filing: Filing,
    /// 一覧のディレクトリの道。
    pub directory: Vec<u8>,
    /// 一覧の番号。
    pub list: u32,
    /// 一覧。
    pub items: Vec<Item>,
    /// 出している問い。
    pub asking: Option<Asking>,
    /// ホストがまだ行っていないこと。
    pub request: Option<Request>,
}

#[cfg(test)]
mod tests;
