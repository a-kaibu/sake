//! レジストリの関数が借りるもの、途中で決まる答え、引数の読み方。キーのハンドルを閉じる関数もここにある。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_core::end::Broken;
use sake_winapi::encoding::Encoding;
pub use sake_winapi::args::{Ansi, Wide};
pub use sake_winapi::encoding::Form;
use sake_kernel32_core::handles::key::{KeyId, KeyRights};
use sake_kernel32_core::handles::{Handles, Object};
use sake_num::host_len;
use sake_winapi::args::{AccessMask, Handle, Hkey};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::RegistryCase;
use crate::answers::{le_bytes, unit_of};
use crate::class::{Class, LONGEST, Written};
use crate::machine::Processor;
use crate::tree::{Known, Node, Registry, Root};

#[cfg(test)]
mod tests;

/// A 版のクラスを 0 まで読むバイト数。これより長いものは UNICODE_STRING に変換できない。
const LONGEST_ANSI_BYTES: usize = 0xFFFF;

/// HKEY_CURRENT_USER
pub const HKEY_CURRENT_USER: u32 = 0x8000_0001;
/// HKEY_LOCAL_MACHINE
pub const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
/// 予め決まったキーの範囲の始め (HKEY_CLASSES_ROOT)。
pub const PREDEFINED_FIRST: u32 = 0x8000_0000;
/// 名前の長さの上限 (A 版はバイト、W 版は UTF-16 の単位。終わりの 0 を除く)。
const MAX_NAME: usize = 255;

/// 処理がそこで終わる理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 関数の値のエラー。
    Told(WinError),
    /// 止まる。
    Halt(Halt),
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Self::Halt(halt)
    }
}

/// 処理の終わり方 `done` の、関数の答え (最後まで済めば 0)。
///
/// # Errors
///
/// 止まった理由。
pub(crate) const fn finish(done: Result<(), Stop>) -> Result<Answer, Halt> {
    match done {
        Ok(()) => Ok(Answer::new(WinError::SUCCESS.number())),
        Err(Stop::Told(error)) => Ok(Answer::new(error.number())),
        Err(Stop::Halt(halt)) => Err(halt),
    }
}

/// 理由 `case` で止まる。
pub(crate) fn refused(case: RegistryCase) -> Halt {
    Halt::Refused(case.into())
}

/// 木に無いはずの無いキーが無い。
pub(crate) const fn lost() -> Halt {
    Halt::Broken(Broken::State("レジストリのキー"))
}

/// 長さをゲストの 32 ビットにする。
pub(crate) fn len32(len: usize) -> Result<u32, Halt> {
    u32::try_from(len).map_err(|_| Halt::Broken(Broken::State("値の長さ")))
}

/// ハンドルの指すキーと、ハンドルを開いたときの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// キー。
    pub id: KeyId,
    /// 権利。
    pub rights: KeyRights,
}

/// レジストリの関数が借りるもの。
pub struct Keys<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// プロセスのレジストリ。
    pub registry: &'a mut Registry,
    /// プロセスのハンドル。
    pub handles: &'a mut Handles,
    /// 今の時刻 (1601 年からの 100 ナノ秒)。キーを最後に書いた時刻にする。
    pub now: u64,
    /// 64 ビットのプログラムか。
    pub wide: bool,
    /// 見せる CPU。
    pub processor: Processor,
    /// A の版の文字列の ANSI のコードページ。
    pub code_page: CodePage,
}

impl Keys<'_> {
    /// 予め決まったキー `root` の番号。
    pub(crate) fn root(&mut self, root: Root) -> KeyId {
        self.registry.root(root, self.processor)
    }

    /// 番号 `id` のキー。
    pub(crate) fn node(&self, id: KeyId) -> Result<&Node, Halt> {
        self.registry.node(id).ok_or(lost())
    }

    /// ハンドルのキー。キーのハンドルでなければ `None`。
    ///
    /// # Errors
    ///
    /// HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキーと、消したキーのハンドル。
    pub(crate) fn resolve(&mut self, Hkey(handle): Hkey) -> Result<Option<Opened>, Halt> {
        let root = match handle {
            HKEY_CURRENT_USER => Root::User,
            // 64 ビットのプロセスの既定の見え方は 64 ビットの方 (guest/x64guid.golden)。
            HKEY_LOCAL_MACHINE if self.wide => Root::Machine64,
            HKEY_LOCAL_MACHINE => Root::Machine,
            PREDEFINED_FIRST.. => return Err(refused(RegistryCase::OtherPredefinedKey)),
            _ => {
                let Some(Object::Key(id, rights)) = self.handles.get(Handle(handle)) else { return Ok(None) };
                return if self.registry.node(id).is_some() { Ok(Some(Opened { id, rights })) } else { Err(refused(RegistryCase::DeletedKeyHandle)) };
            }
        };
        Ok(Some(Opened { id: self.root(root), rights: KeyRights::ALL }))
    }

    /// ハンドルのキー。キーのハンドルでなければ ERROR_INVALID_HANDLE。
    pub(crate) fn opened(&mut self, key: Hkey) -> Result<Opened, Stop> {
        self.resolve(key)?.ok_or(Stop::Told(WinError::INVALID_HANDLE))
    }

    /// 中身を全て知っているキーか確かめる。
    ///
    /// # Errors
    ///
    /// Windows の持つキー。
    pub(crate) fn whole(&self, id: KeyId) -> Result<&Node, Halt> {
        let node = self.node(id)?;
        match node.known {
            Known::All => Ok(node),
            Known::Values | Known::Names | Known::Partial | Known::Installed => Err(refused(RegistryCase::WindowsKeyValuesAndOrder)),
        }
    }

    /// 値を全て知っているキーか確かめる。
    ///
    /// # Errors
    ///
    /// 値を測っていない Windows の持つキー。
    pub(crate) fn valued(&self, id: KeyId) -> Result<&Node, Halt> {
        let node = self.node(id)?;
        match node.known {
            Known::All | Known::Values => Ok(node),
            Known::Names | Known::Partial | Known::Installed => Err(refused(RegistryCase::WindowsKeyValuesAndOrder)),
        }
    }

    /// 番地 `at` の、0 で終わる名前 (NULL は空)。
    ///
    /// # Errors
    ///
    /// 読めない名前、255 文字 (A 版はバイト) を超える名前、A 版のコードページで変換できない名前。
    pub(crate) fn name(&mut self, chars: Encoding, at: Va) -> Result<Vec<u16>, Halt> {
        if at.get() == 0 {
            return Ok(Vec::new());
        }
        let room = MAX_NAME.saturating_add(1);
        let name = match chars {
            Encoding::Ansi => match refuse_fault(self.guest.c_string(at, room), RegistryCase::UnreadableName)? {
                Some(bytes) => Some(codepage::wide(&bytes, self.code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleName))?),
                None => None,
            },
            Encoding::Wide => refuse_fault(self.guest.wide_string(at, room), RegistryCase::UnreadableName)?,
        };
        name.ok_or_else(|| refused(RegistryCase::NameOver255))
    }

    /// 番地 `at` のクラスの名前 (NULL は空)。
    ///
    /// # Errors
    ///
    /// 読めないか変換できなければ [`Halt`]。長すぎれば、A 版は 32767 単位からで ERROR_INVALID_PARAMETER、65535 バイトから (W 版は 32767
    /// 単位から) は ERROR_FILENAME_EXCED_RANGE。
    pub(crate) fn class(&mut self, chars: Encoding, at: Va) -> Result<Class, Stop> {
        if at.get() == 0 {
            return Ok(Class::default());
        }
        let units = match chars {
            Encoding::Ansi => match refuse_fault(self.guest.c_string(at, LONGEST_ANSI_BYTES), RegistryCase::UnreadableName)? {
                Some(bytes) => Some(codepage::wide(&bytes, self.code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleName))?),
                None => None,
            },
            Encoding::Wide => refuse_fault(self.guest.wide_string(at, LONGEST.saturating_add(1)), RegistryCase::UnreadableName)?,
        };
        let units = units.ok_or(Stop::Told(WinError::FILENAME_EXCED_RANGE))?;
        Class::new(units).ok_or(Stop::Told(WinError::INVALID_PARAMETER))
    }

    /// クラスの入れ物 `at` に、クラス `units` の `written` の分と終わりの 0 を版の文字で書く。
    ///
    /// # Errors
    ///
    /// A 版で一文字が一バイトにならないクラス (複数バイトのコードページの長さは測っていない) と、書けない入れ物。
    pub(crate) fn put_class(&mut self, chars: Encoding, at: Va, units: &[u16], written: Written) -> Result<(), Halt> {
        let kept = match written {
            Written::Nothing => return Ok(()),
            Written::Whole => units.len(),
            Written::Cut(kept) => host_len(kept),
        };
        let letters = match chars {
            Encoding::Ansi => {
                let bytes = codepage::ansi(units, self.code_page).filter(|bytes| bytes.len() == units.len()).ok_or_else(|| refused(RegistryCase::UnconvertibleString))?;
                bytes.into_iter().take(kept).collect()
            }
            Encoding::Wide => le_bytes(units.get(..kept).unwrap_or(units)),
        };
        self.put_bytes(at, &unit_of(chars).terminated(&letters))
    }

    /// 番地 `at` の 32 ビットの引数。
    pub(crate) fn argument(&mut self, at: Va) -> Result<u32, Halt> {
        let [value] = refuse_fault(self.guest.words(at), RegistryCase::UnreadableArgs)?;
        Ok(value)
    }

    /// 番地 `at` の `len` バイトの引数。
    pub(crate) fn bytes(&mut self, at: Va, len: u32) -> Result<Vec<u8>, Halt> {
        refuse_fault(self.guest.read_vec(at, host_len(len)), RegistryCase::UnreadableArgs)
    }

    /// 受け取り先 `at` にバイト `bytes` を書く。
    pub(crate) fn put_bytes(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        refuse_fault(self.guest.write(at, bytes), RegistryCase::UnwritableReceiver)
    }

    /// 受け取り先 `at` に 32 ビットの値を書く (NULL なら書かない)。
    pub(crate) fn put(&mut self, at: Va, value: u32) -> Result<(), Halt> {
        if at.get() == 0 { Ok(()) } else { self.put_bytes(at, &value.to_le_bytes()) }
    }

    /// 開いたキーの受け取り先 `out` にハンドル `value` を、プログラムの番地の幅で書く (NULL なら書かない)。
    pub(crate) fn put_handle(&mut self, out: HandleOut, value: u32) -> Result<(), Halt> {
        if out.at().get() == 0 { Ok(()) } else { self.put_bytes(out.at(), &out.encoded(value)) }
    }

    /// 開いたキーの受け取り先を NULL にして、エラー `error` で終わる。
    pub(crate) fn cleared(&mut self, out: HandleOut, error: WinError) -> Stop {
        match self.put_handle(out, 0) {
            Ok(()) => Stop::Told(error),
            Err(halt) => Stop::Halt(halt),
        }
    }

    /// キー `id` を権利 `access` で開いたハンドルを作り、`out` に書く。
    pub(crate) fn hand_out(&mut self, id: KeyId, access: AccessMask, out: HandleOut) -> Result<Handle, Halt> {
        let handle = self.handles.insert(Object::Key(id, KeyRights::of(access.0))).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        self.put_handle(out, handle.0)?;
        Ok(handle)
    }
}

/// `RegCloseKey(キー)`。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー
/// - 後: 予め決まったキーは何もせず 0。開いたキーのハンドルは閉じて 0。他は ERROR_INVALID_HANDLE @test(a_key_handle_closes_once) @test(sake::guests registry::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_close_key(keys: Keys<'_>, (Hkey(key),): (Hkey,)) -> Result<Answer, Halt> {
    finish(match key {
        HKEY_CURRENT_USER | HKEY_LOCAL_MACHINE => Ok(()),
        PREDEFINED_FIRST.. => Err(refused(RegistryCase::OtherPredefinedKey).into()),
        _ if matches!(keys.handles.get(Handle(key)), Some(Object::Key(..))) => {
            keys.handles.remove(Handle(key));
            Ok(())
        }
        _ => Err(Stop::Told(WinError::INVALID_HANDLE)),
    })
}

/// `RegFlushKey(キー)`。sake のレジストリはプロセスの中だけにあるので、書き出すものは無い。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキーと、消したキーのハンドル
/// - 後: キーなら 0、キーでないハンドルは ERROR_INVALID_HANDLE @test(a_key_handle_closes_once) @test(sake::guests registry::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_flush_key(mut keys: Keys<'_>, (key,): (Hkey,)) -> Result<Answer, Halt> {
    finish(keys.opened(key).map(|_| ()))
}
