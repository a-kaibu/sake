//! prctl(2) と seccomp(2)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::capability;
use sake_linux_core::seccomp::{Instruction, Program, Verdict, MOST_INSTRUCTIONS};
use sake_linux_core::status::HugePages;
use sake_linux_core::userns::places::Asker;
use sake_num::{Absent, OrAbsent as _};

use super::{Failure, Outcome, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::thread::NAME;

mod naming;

/// prctl の PR_SET_VMA の番号。
const SET_VMA: u32 = 0x5356_4d41;

/// prctl の PR_SET_PTRACER の番号。
const PTRACER: u32 = 0x5961_6d61;

/// seccomp(2) の命令。
const STRICT: u32 = 0;
const FILTER: u32 = 1;
const ACTION_AVAILABLE: u32 = 2;
const NOTIFICATION_SIZES: u32 = 3;
/// SECCOMP_SET_MODE_FILTER の旗。
const SYNCHRONIZE: u32 = 1;
const LOG: u32 = 2;
const SPECULATE: u32 = 4;
const LISTENER: u32 = 8;
const SYNCHRONIZE_ERRNO: u32 = 16;
const WAIT_KILLABLE: u32 = 32;
const EVERY_FLAG: u32 = SYNCHRONIZE | LOG | SPECULATE | LISTENER | SYNCHRONIZE_ERRNO | WAIT_KILLABLE;
/// `struct seccomp_notif`・`seccomp_notif_resp`・`seccomp_data` のバイト数。
const NOTIFICATION: [u16; 3] = [80, 24, 64];

/// 濾過を重ねる頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confining {
    /// 確かめを通った濾過。
    pub program: Program,
    /// 同じプロセスの他のスレッドもそろえる (TSYNC) なら、そろえられないときの失敗のしかた。
    pub synchronize: Option<Unsynchronized>,
    /// 通知の記述子を作る (`SECCOMP_FILTER_FLAG_NEW_LISTENER`) なら、受け取った後は終わらせるシグナルだけが中断するか (`WAIT_KILLABLE_RECV`)。
    pub listen: Option<bool>,
}

/// TSYNC でそろえられないスレッドがあるときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsynchronized {
    /// そのスレッドの番号。
    Thread,
    /// ESRCH (SECCOMP_FILTER_FLAG_TSYNC_ESRCH)。
    Missing,
}

/// PR_CAP_AMBIENT の命令 `operation` を、権限 `capability` と余りの引数 `rest` で行う。
///
/// # 契約
/// - 拒む: 余った引数、無い権限の番号、無い命令は EINVAL、周りの権限を立てる命令は EPERM (引き継ぐ権限が無い)
/// - 後: 調べる命令と下ろす命令は 0 @test(runtime_calls_match_linux)
fn ambient(operation: u64, capability: u64, rest: [u64; 2]) -> Result<u64, Failure> {
    // (PR_CAP_AMBIENT_IS_SET・RAISE・LOWER・CLEAR_ALL)
    let known = match operation {
        1..=3 => capability <= capability::LAST,
        4 => capability == 0,
        _ => false,
    };
    if !known || rest != [0; 2] {
        return Err(Errno::Invalid.into());
    }
    if operation == 2 { Err(Errno::NotPermitted.into()) } else { Ok(0) }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// prctl(2)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、無い権限の番号や余った引数なら EINVAL、他の命令は扱わない使い方
    /// - 後: 命令 15 は `at` の文字列を名前にし、命令 16 は名前の 16 バイトを `at` へ書く。命令 23 は、ある権限なら 1。no_new_privs と
    ///   seccomp の命令 @test(runtime_calls_match_linux) @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self.memory, self.thread — スタックを伸ばすか前の部分を書いた後で断る
    pub(super) fn process_control(&mut self, command: u32, arguments: [u64; 4]) -> Result<Outcome, Failure> {
        let [at, third, fourth, fifth] = arguments;
        let answer = match command {
            // PR_SET_NAME。
            15 => {
                let mut text = [0; NAME - 1];
                let copied = self.memory.copy_in(at, &mut text)?;
                let read = text.get(..copied).ok_or_else(|| state("読めた名前の長さ"))?;
                let name = read.split(|byte| *byte == 0).next().absent(Absent::Empty, &[]);
                // 終わりの 0 か 15 バイト目より先に、触れられない番地に当たった。
                if name.len() == copied && copied < text.len() {
                    return Err(Errno::BadAddress.into());
                }
                self.thread.rename(name);
                0
            }
            // PR_GET_DUMPABLE。
            3 => u64::from(self.thread.credentials().dumpable),
            // PR_SET_DUMPABLE。0 と 1 だけを受ける。
            4 => match at {
                0 | 1 => {
                    self.thread.dump(at == 1);
                    0
                }
                _ => return Err(Errno::Invalid.into()),
            },
            // PR_GET_NAME。
            16 => {
                if self.memory.copy_out(at, &self.thread.name())? < NAME {
                    return Err(Errno::BadAddress.into());
                }
                0
            }
            // PR_SET_PTRACER は Yama のある Linux の命令で、sake には Yama が無い。
            PTRACER => return Err(Errno::Invalid.into()),
            // PR_GET_SECCOMP。
            21 => u64::from(self.thread.confinement.mode()),
            // PR_SET_SECCOMP。旗は渡せない。
            22 => return match at {
                1 => self.restrict(),
                2 => self.filter(0, third),
                _ => Err(Errno::Invalid.into()),
            },
            // PR_CAPBSET_READ。普通のプロセスの境界の集まりには全ての権限があり、無い番号は EINVAL (libcap が始めに調べる)。
            23 => {
                if at > capability::LAST {
                    return Err(Errno::Invalid.into());
                }
                1
            }
            // PR_GET_KEEPCAPS。
            7 => u64::from(self.thread.keeps_capabilities),
            // PR_SET_KEEPCAPS。0 と 1 だけを受ける。
            8 => match at {
                0 | 1 => {
                    self.thread.keeps_capabilities = at == 1;
                    0
                }
                _ => return Err(Errno::Invalid.into()),
            },
            // PR_GET_SECUREBITS。立てた旗は無い。
            27 => 0,
            // PR_CAP_AMBIENT。引き継ぐ権限の集まりは空なので、周りの権限は一つも立たない。
            47 => ambient(at, third, [fourth, fifth])?,
            // PR_SET_NO_NEW_PRIVS。
            38 => {
                if at != 1 || [third, fourth, fifth] != [0; 3] {
                    return Err(Errno::Invalid.into());
                }
                self.thread.no_new_privileges = true;
                0
            }
            // PR_GET_NO_NEW_PRIVS。
            39 => {
                if [at, third, fourth, fifth] != [0; 4] {
                    return Err(Errno::Invalid.into());
                }
                u64::from(self.thread.no_new_privileges)
            }
            // PR_SET_THP_DISABLE。
            41 => {
                if [third, fourth, fifth] != [0; 3] {
                    return Err(Errno::Invalid.into());
                }
                self.process.huge_pages = if at == 0 { HugePages::Allowed } else { HugePages::Disabled };
                0
            }
            // PR_GET_THP_DISABLE。
            42 => {
                if [at, third, fourth, fifth] != [0; 4] {
                    return Err(Errno::Invalid.into());
                }
                u64::from(self.process.huge_pages == HugePages::Disabled)
            }
            // PR_SET_VMA。名前を付ける命令 (0) だけがある。
            SET_VMA => return self.name_anonymous(at, third, fourth, fifth),
            _ => return Err(Failure::Unsupported(Case::ProcessControl)),
        };
        Ok(Outcome::Answer(answer))
    }

    /// seccomp(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない命令や旗、命令に合わない引数なら EINVAL、読めなければ EFAULT、知らない扱いを尋ねれば EOPNOTSUPP
    /// - 後: 縛りを替えるか、尋ねた内容を答える @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self.memory, self.thread — 前の部分を書いた後で断る
    pub(super) fn seccomp(&mut self, operation: u32, flags: u32, at: u64) -> Result<Outcome, Failure> {
        match operation {
            STRICT if flags == 0 && at == 0 => self.restrict(),
            FILTER => self.filter(flags, at),
            ACTION_AVAILABLE if flags == 0 => {
                let mut action = [0; 4];
                if self.memory.copy_in(at, &mut action)? < action.len() {
                    return Err(Errno::BadAddress.into());
                }
                if !Verdict::known(u32::from_le_bytes(action)) {
                    return Err(Errno::NotSupported.into());
                }
                Ok(Outcome::Answer(0))
            }
            NOTIFICATION_SIZES if flags == 0 => {
                let bytes: Vec<u8> = NOTIFICATION.iter().flat_map(|size| size.to_le_bytes()).collect();
                if self.memory.copy_out(at, &bytes)? < bytes.len() {
                    return Err(Errno::BadAddress.into());
                }
                Ok(Outcome::Answer(0))
            }
            _ => Err(Errno::Invalid.into()),
        }
    }

    /// SECCOMP_SET_MODE_STRICT。
    fn restrict(&mut self) -> Result<Outcome, Failure> {
        self.thread.confinement.restrict().map_err(|_| Errno::Invalid)?;
        Ok(Outcome::Answer(0))
    }

    /// SECCOMP_SET_MODE_FILTER。`at` は `struct sock_fprog`。
    fn filter(&mut self, flags: u32, at: u64) -> Result<Outcome, Failure> {
        if flags & !EVERY_FLAG != 0
            || (flags & (SYNCHRONIZE | LISTENER) == SYNCHRONIZE | LISTENER && flags & SYNCHRONIZE_ERRNO == 0)
            || (flags & WAIT_KILLABLE != 0 && flags & LISTENER == 0)
        {
            return Err(Errno::Invalid.into());
        }
        let program = self.program(at)?;
        let synchronize = (flags & SYNCHRONIZE != 0).then_some(if flags & SYNCHRONIZE_ERRNO == 0 { Unsynchronized::Thread } else { Unsynchronized::Missing });
        let listen = (flags & LISTENER != 0).then_some(flags & WAIT_KILLABLE != 0);
        Ok(Outcome::Confine(Confining { program, synchronize, listen }))
    }

    /// `at` の `struct sock_fprog` の指す濾過を読んで確かめる。
    fn program(&mut self, at: u64) -> Result<Program, Failure> {
        // (長さは 2 バイトで、番地はポインタの境に置く)
        let word = self.abi.word();
        let mut header = [0; 16];
        let header = header.get_mut(..word.saturating_mul(2)).ok_or_else(|| state("sock_fprog の長さ"))?;
        if self.memory.copy_in(at, header)? < header.len() {
            return Err(Errno::BadAddress.into());
        }
        let &[low, high, ..] = &*header else { return Err(state("sock_fprog の長さ").into()) };
        let length = usize::from(u16::from_le_bytes([low, high]));
        let address = self.abi.decode(header.get(word..).ok_or_else(|| state("sock_fprog の番地"))?);
        let &[address] = address.as_slice() else { return Err(state("sock_fprog の番地").into()) };
        // (命令の番地が 0 なら、読む前に断る)
        if length == 0 || length > MOST_INSTRUCTIONS || address == 0 {
            return Err(Errno::Invalid.into());
        }
        // (濾過を重ねるには、no_new_privs か、自分の名前空間の CAP_SYS_ADMIN が要る)
        let process = self.process.number();
        let asker = Asker { process, user: self.thread.user() };
        if !self.thread.no_new_privileges && !self.disk.users.capable_in(asker, self.disk.users.place(process)) {
            return Err(Errno::Access.into());
        }
        let mut bytes = vec![0; length.saturating_mul(8)];
        if self.memory.copy_in(address, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let (instructions, _) = bytes.as_chunks::<8>();
        let instructions: Vec<Instruction> = instructions.iter().map(|&[a, b, taken, other, c, d, e, f]| Instruction { code: u16::from_le_bytes([a, b]), taken, other, value: u32::from_le_bytes([c, d, e, f]) }).collect();
        Program::check(&instructions).ok_or_else(|| Errno::Invalid.into())
    }
}
