//! プロセスの状態を読み書きする関数 (assert、鍵、乱数、エラーの文、環境変数、数の読み取り、`dirname`)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::Refusal;
use sake_guestmem::region::Region;
use sake_mac_core::number::{self, Number, Value};
use sake_mac_core::message::{line, message};
use sake_mac_core::stdio::Assertion;
use sake_mem::guest::len64;
use sake_process::input::Input;
use super::super::{Service, Stop, errno};
use crate::dynamic::LIBRARY;
use crate::end::Case;
use super::{Done, Target};

/// `strerror` の文の入れ物の大きさ (`NL_TEXTMAX`)。
const DESCRIPTION: u64 = 2048;

/// `dirname` の入れ物の大きさ (`MAXPATHLEN`)。
const PATH_ROOM: u64 = 1024;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `__assert_rtn`: 標準エラー出力に書いてから `abort` する。`function` が -1 なら関数の名前を書かない。
    pub(super) fn assertion(&mut self, function: u64, file: u64, line: u64, expression: u64) -> Result<Done, Stop> {
        let (expression, file) = (self.whole(expression)?, self.whole(file)?);
        let function = if function == u64::MAX { None } else { Some(self.whole(function)?) };
        let [a, b, c, d, ..] = line.to_le_bytes();
        let message = sake_mac_core::stdio::assertion(Assertion { expression: &expression, function: function.as_deref(), file: &file, line: i32::from_le_bytes([a, b, c, d]) });
        self.print(Target::Standard(2), &message)?;
        self.flush_all()?;
        Ok(Done::Abort)
    }

    /// `pthread_key_create(key, destructor)`。鍵を作り切った後は EAGAIN。
    ///
    /// (後始末の関数は、作ったスレッドが終わるときに呼ぶもので、`exit` では呼ばない)
    pub(super) fn create_key(&mut self, at: u64, destructor: u64) -> Result<u64, Stop> {
        let Some(key) = self.libc.keys.create(destructor) else { return Ok(u64::from(errno(Refusal::WouldBlock))) };
        let data = key.0.to_le_bytes();
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(0)
    }

    /// `rand()`。
    pub(super) fn random(&mut self) -> u64 {
        // (`srand` をしていないときの始まりは 1)
        self.libc.random = sake_mac_core::random::next(self.libc.random.max(1));
        u64::from(self.libc.random)
    }

    /// `strerror(number)`: どの番号の文も、同じ一つの入れ物に返す。表に無い番号は errno に EINVAL を残す。
    pub(super) fn describe(&mut self, number: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = number.to_le_bytes();
        let message = message(i32::from_le_bytes([a, b, c, d]));
        if self.libc.described == 0 {
            self.libc.described = self.allocate(DESCRIPTION)?;
        }
        let at = self.libc.described;
        self.store(at, &[&message.text[..], b"\0"].concat())?;
        if message.unknown {
            self.set_errno(errno(Refusal::Invalid))?;
        }
        Ok(at)
    }

    /// `perror(prefix)`: `errno` の文を標準エラー出力に書く。
    pub(super) fn complain(&mut self, prefix: u64) -> Result<u64, Stop> {
        let held = self.take(LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE)), 4)?;
        let &[a, b, c, d] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
        let prefix = if prefix == 0 { None } else { Some(self.whole(prefix)?) };
        let text = line(prefix.as_deref(), &message(i32::from_le_bytes([a, b, c, d])));
        self.print(Target::Standard(2), &text)?;
        Ok(0)
    }

    /// `at` の文字列の先頭の数を読んで値を返し、`end` があれば読み終えた番地を書く。
    pub(super) fn converted(&mut self, at: u64, end: Option<u64>, base: i32, value: fn(Number) -> Value) -> Result<u64, Stop> {
        let text = self.whole(at)?;
        let number = number::read(&text, base);
        if let Some(end) = end.filter(|end| *end != 0) {
            let past = at.wrapping_add(len64(number.end)).to_le_bytes();
            if self.memory.copy_out(self.files, end, &past)? < past.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
        }
        let value = value(number);
        if let Some(error) = value.errno {
            self.set_errno(error)?;
        }
        Ok(value.bits)
    }

    /// ゲストの 8 バイト。
    pub(super) fn word(&mut self, at: u64) -> Result<u64, Stop> {
        let mut word = [0; 8];
        if self.memory.copy_in(self.files, at, &mut word)? < word.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(u64::from_le_bytes(word))
    }

    /// `getenv(name)`。
    pub(super) fn variable(&mut self, at: u64) -> Result<u64, Stop> {
        let mut name = self.whole(at)?;
        // (macOS は名前を最初の `=` で切る)
        if let Some(cut) = name.iter().position(|byte| *byte == b'=') {
            name.truncate(cut);
        }
        self.environment(&name)
    }

    /// 環境の並びの「名前=値」のうち、名前が `name` の最初の値の番地。無ければ NULL。
    pub(super) fn environment(&mut self, name: &[u8]) -> Result<u64, Stop> {
        let slot = LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE.saturating_add(sake_mac_core::libsystem::ENVIRONMENT)));
        let mut entry = self.word(slot)?;
        loop {
            let text = self.word(entry)?;
            if text == 0 {
                return Ok(0);
            }
            let value = len64(name.len()).saturating_add(1);
            let known = self.string(text, name.len().saturating_add(1))?;
            if known.strip_prefix(name) == Some(b"=") {
                return Ok(text.wrapping_add(value));
            }
            entry = entry.wrapping_add(8);
        }
    }

    /// `dirname(path)`: どの道の親も、同じ一つの入れ物に返す。
    pub(super) fn directory(&mut self, path: u64) -> Result<u64, Stop> {
        let path = if path == 0 { Vec::new() } else { self.whole(path)? };
        let mut parent = sake_mac_core::path::parent(&path);
        parent.push(0);
        if self.libc.parent == 0 {
            self.libc.parent = self.allocate(PATH_ROOM)?;
        }
        let at = self.libc.parent;
        self.store(at, &parent)?;
        Ok(at)
    }
}
