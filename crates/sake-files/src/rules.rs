//! OS の層が選ぶ決まりと、始めの形。

use crate::{Capacity, Names, Process, Time};

/// ディレクトリの大きさの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectorySize {
    /// 空のときの大きさ。
    pub empty: u64,
    /// 名前一つごとに増える大きさ。
    pub each: u64,
}

/// ディレクトリのリンク数の示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryLinks {
    /// 2 と、中の全ての名前の数。
    Entries,
    /// 2 と、中のディレクトリの数。
    Directories,
}

/// 新しいものの属するグループ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewGroup {
    /// 入れるディレクトリのグループ。
    OfDirectory,
    /// 作る利用者のグループ。入れるディレクトリが set-group-ID なら、そのディレクトリのグループで、ディレクトリは印も受け継ぐ。
    OfCreator,
}

/// 確かめる順と断り方の流儀。値だけでは表せない違いを、カーネルの系統で分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// macOS (XNU)。
    Xnu,
    /// Linux。
    Linux,
}

/// 読んだ時刻の残し方 (置き場所の付け方で決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 変えた時刻のどちらかより新しくないか、一日以上前のときだけ残す (relatime)。
    Relative,
    /// 読むたびに残す (strictatime)。
    Always,
    /// 変えた時刻より古いものを読んだら、次にその時刻を見るか変えるか閉じるときに残す (macOS の APFS)。
    Deferred,
}

/// OS と置き場所ごとに違う意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// 確かめる順と断り方。
    pub manner: Manner,
    /// 名前の比べ方。
    pub names: Names,
    /// 名前の一区切りの長さの上限。
    pub name_max: usize,
    /// 名前の全体の長さの上限 (終わりの 0 を含まない)。
    pub path_max: usize,
    /// たどれるシンボリックリンクの数の上限。
    pub links_max: u32,
    /// シンボリックリンクの指す名前がこの長さを超えれば、内容と同じに置き場所を使う。
    pub link_inline: usize,
    /// パイプの入れ物の、確かめた大きさ。
    pub pipe: Capacity,
    /// ディレクトリの大きさ。
    pub directory_size: DirectorySize,
    /// ディレクトリのリンク数。
    pub directory_links: DirectoryLinks,
    /// 新しいもののグループ。
    pub new_group: NewGroup,
    /// 読んだ時刻の残し方。
    pub reading: Reading,
}

impl Rules {
    /// macOS 26 の、普通の APFS (名前の大文字と小文字を保ち、区別しない)。
    pub const MACOS: Rules = Rules {
        manner: Manner::Xnu,
        names: Names::FoldCase,
        name_max: 255,
        path_max: 1023,
        links_max: 32,
        link_inline: usize::MAX,
        pipe: Capacity::Known(512),
        directory_size: DirectorySize { empty: 64, each: 32 },
        directory_links: DirectoryLinks::Entries,
        new_group: NewGroup::OfDirectory,
        reading: Reading::Deferred,
    };

    /// Linux の tmpfs。パイプは 16 個のページ。
    pub const LINUX: Rules = Rules {
        manner: Manner::Linux,
        names: Names::Exact,
        name_max: 255,
        path_max: 4095,
        links_max: 40,
        link_inline: 127,
        pipe: Capacity::Pages(16),
        directory_size: DirectorySize { empty: 40, each: 20 },
        directory_links: DirectoryLinks::Directories,
        new_group: NewGroup::OfCreator,
        reading: Reading::Relative,
    };
}

/// プロセスの利用者とグループ (実効)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// 利用者の番号。
    pub user: u32,
    /// グループの番号。
    pub group: u32,
}

/// 始めるときのプロセスと置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// プロセスの番号。
    pub process: Process,
    /// プロセスの利用者とグループ。
    pub identity: Identity,
    /// 根のディレクトリの持ち主とグループ。
    pub root: Identity,
    /// 根のディレクトリの権限。
    pub mode: u16,
    /// 作るものから外す権限 (umask)。
    pub mask: u16,
    /// 記述子の数の上限。
    pub descriptors: i32,
    /// 始めた時刻。
    pub now: Time,
}
