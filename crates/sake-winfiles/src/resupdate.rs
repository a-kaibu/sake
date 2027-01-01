//! 資源の書き換え (kernel32 の `BeginUpdateResource`・`UpdateResource`・`EndUpdateResource`) の覚えと、更新のハンドル。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

#[cfg(test)]
mod tests;
mod updating;

use sake_host::HostPath;
use sake_kernel32_core::files::names::NamePage;
use sake_ordered::BTreeMap;
use sake_pe::update::Tree;
use sake_save::Save;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

pub use self::updating::{UpdateArgs, update_resource_a, update_resource_w};

/// 利用者の番地の終わり。
const USER_END: u32 = 0x8000_0000;

/// 固定のブロックとして見たハンドルから、`UpdateResource`・`EndUpdateResource` が最初に読む欄までのバイトの数。
const UPDATE_FIELD: u32 = 0x18;

/// 開いている更新。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Update {
    /// 書き直すファイル。
    pub path: HostPath,
    /// 書き直す資源の表。
    pub tree: Tree,
    /// 無い資源を消したか (以後は何も書かない)。
    pub poisoned: bool,
}

/// ファイルを読み書きする間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 開くために読んでいる。
    Begin {
        /// 書き直すファイル。
        path: HostPath,
        /// 今の資源を捨てる。
        discard: bool,
    },
    /// 書き直すために読んでいる。
    End {
        /// 書き直すファイル。
        path: HostPath,
        /// 書き直した後の資源の木。
        tree: Tree,
        /// 書き直した中身 (読み終えるまで空)。
        data: Vec<u8>,
    },
    /// 書き直した中身を書いている。
    Write,
}

/// 開いている更新と、読み書きの続き。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Updates {
    /// ハンドル (ヒープの番地) ごとの更新。
    pub open: BTreeMap<u32, Update>,
    /// 読み書きの要求ごとの続き。
    pub stages: BTreeMap<kome::IoId, Stage>,
}

impl Updates {
    /// 要求 `io` の続きを忘れる。
    pub fn forget(&mut self, io: kome::IoId) {
        self.stages.remove(&io);
    }
}

/// 資源の書き換えの触る所。
pub trait Updating {
    /// ゲストのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 開いている更新。
    fn updates(&mut self) -> &mut Updates;

    /// A 版の名前を読むコードページ。
    fn name_page(&self) -> NamePage;
}

/// 更新のハンドルを固定した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 開いている更新。
    Open,
    /// どの更新も指さず、固定しても番地が得られない。
    Nothing,
}

/// 更新のハンドル `handle` を、Windows の `GlobalLock` と同じく見る。開いていないハンドルは、下 3 ビットが 4 の
/// 動かせるブロックの手か利用者の番地でなければ固定のブロックの番地で、0x18 バイト先の欄を読む。
///
/// # Errors
///
/// 固定のブロックとして読もうとした欄に触れられなければ [`Halt::Fault`]。
pub fn locked(state: &mut dyn Updating, handle: Handle) -> Result<Held, Halt> {
    if state.updates().open.contains_key(&handle.0) {
        return Ok(Held::Open);
    }
    if handle.0 != 0 && handle.0 & 7 != 4 && handle.0 < USER_END {
        state.guest().read_into(Va::new(handle.0.wrapping_add(UPDATE_FIELD)), &mut [0; 4])?;
    }
    Ok(Held::Nothing)
}
