//! `NSData` と、`NSString` との間の符号の変換。中身はゲストのメモリに置く。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Failure, Path, Refusal, Replace};
use sake_guestmem::region::Region;
use sake_mac_core::foundation::encoding::Encoding;
use sake_mac_core::foundation::errors;
use sake_mac_core::foundation::library::Added;
use sake_mac_core::foundation::string;
use sake_mac_core::objc::objects::Receiver;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::faults::Fault;
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 扱う中身の長さの上限。
const LONGEST: u64 = 1 << 24;

/// `NSData` の中身の置き場所。
#[derive(Clone, Copy)]
pub(super) struct Buffer {
    pub(super) at: u64,
    length: u64,
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSData` と符号の変換の `method` を行う。
    pub(super) fn blob_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: Added) -> Result<u64, Stop> {
        let (this, first) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let (second, third) = (cpu.reg(Reg::R10), cpu.reg(Reg::R8));
        Ok(match method {
            Added::Data => self.data(messaging, this, &[])?,
            Added::DataWithBytes => {
                let bytes = self.bytes_at(first, second)?;
                self.data(messaging, this, &bytes)?
            }
            Added::DataWithFile => self.file_data(messaging, this, first, (second, third))?,
            Added::DataWithPath => self.file_data(messaging, this, first, (0, 0))?,
            Added::InitData => {
                let bytes = self.held_bytes(messaging, first)?;
                let buffer = self.buffer(&bytes)?;
                messaging.held.data.insert(this, buffer);
                this
            }
            // (同じ中身は同じ `hash`。値そのものは当てにできないので、長さにする)
            Added::Length | Added::DataHash => held(messaging, this)?.length,
            Added::Bytes => held(messaging, this)?.at,
            Added::GetBytes => {
                let bytes = self.held_bytes(messaging, this)?;
                let end = second.checked_add(third).ok_or_else(argument)?;
                let (start, end) = (usize::try_from(second).map_err(|_| argument())?, usize::try_from(end).map_err(|_| argument())?);
                self.give(first, bytes.get(start..end).ok_or_else(argument)?)?;
                0
            }
            Added::SameData => {
                let same = messaging.held.data.contains_key(&first) && self.held_bytes(messaging, first)? == self.held_bytes(messaging, this)?;
                u64::from(same)
            }
            Added::WriteToFile => self.write_data(messaging, this, first, second)?,
            Added::Encode => {
                let encoding = Encoding::from_value(first).ok_or_else(argument)?;
                let units = self.units(messaging, this)?;
                match encoding.encode(&units).map_err(|_| argument())? {
                    Some(bytes) => self.data_of(messaging, &bytes)?,
                    None => 0,
                }
            }
            Added::DecodeData => {
                let bytes = self.held_bytes(messaging, first)?;
                self.decode(messaging, this, &bytes, second)?
            }
            Added::DecodeBytes => {
                let bytes = self.bytes_at(first, second)?;
                self.decode(messaging, this, &bytes, third)?
            }
            Added::IndexSet | Added::IndexSetWithIndex | Added::IndexSetWithRange | Added::Count | Added::FirstIndex | Added::LastIndex | Added::ContainsIndex | Added::IndexGreaterThan | Added::IndexLessThan | Added::SameIndexes | Added::IndexHash | Added::Lock | Added::TryLock | Added::Unlock | Added::InitWithCondition | Added::Condition | Added::LockWhen | Added::TryLockWhen | Added::UnlockWith | Added::Error | Added::Domain | Added::Code | Added::UserInfo | Added::Description | Added::SameError | Added::ErrorHash => return Err(unhandled(end::Messaging::Receiver)),
        })
    }

    fn bytes_at(&mut self, at: u64, length: u64) -> Result<Vec<u8>, Stop> {
        if length > LONGEST {
            return Err(argument());
        }
        let mut bytes = vec![0; usize::try_from(length).map_err(|_| argument())?];
        if self.memory.copy_in(self.files, at, &mut bytes)? < bytes.len() {
            return Err(argument());
        }
        Ok(bytes)
    }

    fn held_bytes(&mut self, messaging: &Messaging, data: u64) -> Result<Vec<u8>, Stop> {
        let buffer = held(messaging, data)?;
        self.bytes_at(buffer.at, buffer.length)
    }

    /// `bytes` を写した置き場所。
    fn buffer(&mut self, bytes: &[u8]) -> Result<Buffer, Stop> {
        let at = self.allocate(len64(bytes.len()).max(1))?;
        if at == 0 {
            return Err(Stop::Errno(crate::calls::NO_MEMORY));
        }
        self.give(at, bytes)?;
        Ok(Buffer { at, length: len64(bytes.len()) })
    }

    /// `isa` のクラスの、中身が `bytes` の自動解放するデータ。
    fn data(&mut self, messaging: &mut Messaging, isa: u64, bytes: &[u8]) -> Result<u64, Stop> {
        let buffer = self.buffer(bytes)?;
        let at = self.autoreleased(messaging, isa, &[])?;
        messaging.held.data.insert(at, buffer);
        Ok(at)
    }

    /// `NSData` のクラスの、中身が `bytes` のデータ。
    fn data_of(&mut self, messaging: &mut Messaging, bytes: &[u8]) -> Result<u64, Stop> {
        let isa = messaging.runtime.named(b"NSData").ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        self.data(messaging, isa, bytes)
    }

    /// ファイルの道の文字列 `path` のバイト。
    fn path_bytes(&mut self, messaging: &Messaging, path: u64) -> Result<Vec<u8>, Stop> {
        let units = self.given_units(messaging, path)?;
        string::utf8(&units).ok_or_else(argument)
    }

    fn file_data(&mut self, messaging: &mut Messaging, isa: u64, path: u64, (options, error): (u64, u64)) -> Result<u64, Stop> {
        // (1 と 8 は写さずに読む指定、2 はキャッシュに残さない指定で、中身は同じ)
        if !matches!(options, 0 | 1 | 2 | 8) {
            return Err(argument());
        }
        let path = self.path_bytes(messaging, path)?;
        let how = crate::calls::flags::opening(0, 0).map_err(|_| argument())?;
        let fd = match self.files.open(Path::here(&path), how) {
            Ok(fd) => fd,
            Err(Failure::Refused(Refusal::NoEntry)) => {
                if error != 0 {
                    let name = path.rsplit(|&byte| byte == b'/').next().absent(Absent::Empty, &[]);
                    let name = std::str::from_utf8(name).map_err(|_| argument())?;
                    let isa = messaging.runtime.named(b"NSError").ok_or_else(argument)?;
                    let fault = self.autoreleased(messaging, isa, &[])?;
                    messaging.held.errors.insert(fault, Fault::file(errors::missing_file(name)));
                    self.give(error, &fault.to_le_bytes())?;
                }
                return Ok(0);
            }
            Err(_) => return Err(argument()),
        };
        let mut bytes = Vec::new();
        let mut part = vec![0; 1 << 16];
        loop {
            let read = self.files.read(fd, &mut part).map_err(|_| argument())?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(part.get(..read).ok_or_else(argument)?);
            if len64(bytes.len()) > LONGEST {
                return Err(argument());
            }
        }
        self.files.close(fd)?;
        self.data(messaging, isa, &bytes)
    }

    /// `writeToFile:atomically:` の答え。書き換えは、隣に書いてから名前を付け替える。
    fn write_data(&mut self, messaging: &Messaging, data: u64, path: u64, atomically: u64) -> Result<u64, Stop> {
        let bytes = self.held_bytes(messaging, data)?;
        let path = self.path_bytes(messaging, path)?;
        let beside = [path.as_slice(), b".sake-atomic"].concat();
        // (`BOOL` は下の 8 ビット)
        let [atomically, ..] = atomically.to_le_bytes();
        let written = if atomically == 0 { &path } else { &beside };
        // (`O_WRONLY | O_CREAT | O_TRUNC`、書き換えは `O_EXCL` も)
        let flags = if atomically == 0 { 0x601 } else { 0xA01 };
        let how = crate::calls::flags::opening(flags, 0o644).map_err(|_| argument())?;
        let fd = match self.files.open(Path::here(written), how) {
            Ok(fd) => fd,
            Err(Failure::Refused(Refusal::NoEntry)) => return Ok(0),
            Err(_) => return Err(argument()),
        };
        self.files.write(fd, &bytes)?;
        self.files.close(fd)?;
        if written != &path {
            self.files.rename(Path::here(written), Path::here(&path), Replace::Over)?;
        }
        Ok(1)
    }

    /// `this` (`alloc` した文字列) に `bytes` を読み込む。読めなければ手放して `nil`。
    fn decode(&mut self, messaging: &mut Messaging, this: u64, bytes: &[u8], encoding: u64) -> Result<u64, Stop> {
        let encoding = Encoding::from_value(encoding).ok_or_else(argument)?;
        if let Some(units) = encoding.decode(bytes).map_err(|_| argument())? {
            messaging.strings.insert(this, units);
            return Ok(this);
        }
        let isa = self.pointer(this)?;
        if messaging.objects.release(Receiver { at: this, class: isa }) {
            self.free_object(messaging, this)?;
        }
        Ok(0)
    }
}

/// `at` のデータの置き場所。
fn held(messaging: &Messaging, at: u64) -> Result<Buffer, Stop> {
    messaging.held.data.get(&at).copied().ok_or_else(|| unhandled(end::Messaging::Receiver))
}
