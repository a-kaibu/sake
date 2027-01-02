//! 拡張属性の呼び出し。

use sake_files::Links;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Carrier, From, Path, Placing};
use sake_guestmem::region::Region;
use sake_mem::guest::len64;
use sake_linux_core::xattr;

use super::{Failure, Service};
use crate::calls::files::failure;
use crate::errno::Errno;
use crate::input::Input;

/// 属性を持つものの指し方。
#[derive(Clone, Copy, Debug)]
pub(super) enum Subject {
    /// 名前。最後のシンボリックリンクをたどる。
    Followed(u64),
    /// 名前。最後のシンボリックリンクそのもの。
    Link(u64),
    /// 記述子。
    Open(i32),
}

/// 拡張属性への呼び出し。
#[derive(Clone, Copy, Debug)]
pub(super) enum Extended {
    /// setxattr(2)。
    Set,
    /// getxattr(2)。
    Get,
    /// listxattr(2)。
    List,
    /// removexattr(2)。
    Remove,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 名前か記述子を引く。
    fn carrier(&mut self, subject: Subject) -> Result<Carrier, Failure> {
        let (at, follow) = match subject {
            Subject::Followed(at) => (at, Links::Follow),
            Subject::Link(at) => (at, Links::Keep),
            Subject::Open(fd) => return self.disk.files.carrier_open(fd).map_err(failure),
        };
        let name = self.name_at(at)?;
        self.disk.files.carrier(Path { from: From::Current, name: &name }, follow).map_err(failure)
    }

    /// ゲストの `at` の属性の名前。
    fn attribute_name(&mut self, at: u64) -> Result<Vec<u8>, Failure> {
        // (終わりの 0 を含めて、最も長い名前より一つ多く読む)
        let read = self.text_at(at, xattr::NAME_MOST.saturating_add(1))?;
        Ok(xattr::named(read)?)
    }

    /// 答え `bytes` を `room` バイトの `at` へ返す。
    fn hand_back(&mut self, bytes: &[u8], at: u64, room: u32) -> Result<u64, Failure> {
        if xattr::written(bytes.len(), room)? && self.memory.copy_out(at, bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(len64(bytes.len()))
    }

    /// 拡張属性の呼び出し。引数は Linux の順: ものの後に、名前・値の番地・大きさ・旗。
    ///
    /// # 契約
    /// - 拒む: [`Files::set_attribute`](sake_files::Files::set_attribute) などの通り。読めない番地は EFAULT
    /// - 後: 値か名前の並びの長さ、置くか除けば 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、書けない所の前の部分
    pub(super) fn attributes(&mut self, wanted: Extended, subject: Subject, [name, value, size, flags]: [u64; 4]) -> Result<u64, Failure> {
        let size = low32(size);
        match wanted {
            Extended::Set => {
                let of = self.carrier(subject)?;
                let xattr::Conditions { create, replace } = xattr::conditions(low32(flags))?;
                let name = self.attribute_name(name)?;
                let mut bytes = vec![0; usize::try_from(xattr::value_length(size)?).map_err(|_| Errno::ArgumentsTooLong)?];
                if self.memory.copy_in(value, &mut bytes)? < bytes.len() {
                    return Err(Errno::BadAddress.into());
                }
                self.disk.files.set_attribute(&of, &name, &bytes, Placing { create, replace }).map_err(failure)?;
                Ok(0)
            }
            Extended::Get => {
                let of = self.carrier(subject)?;
                let name = self.attribute_name(name)?;
                let held = self.disk.files.attribute(&of, &name).map_err(failure)?.to_vec();
                self.hand_back(&held, value, size)
            }
            // (一覧には名前が無いので、値の番地と大きさが一つ前にある)
            Extended::List => {
                let of = self.carrier(subject)?;
                let names = self.disk.files.attribute_names(&of).map_err(failure)?;
                self.hand_back(&names, name, low32(value))
            }
            Extended::Remove => {
                let of = self.carrier(subject)?;
                let name = self.attribute_name(name)?;
                self.disk.files.remove_attribute(&of, &name).map_err(failure)?;
                Ok(0)
            }
        }
    }
}
