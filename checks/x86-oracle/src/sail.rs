//! 任意の状態から任意の 64 ビットの命令を一つだけ、x86 の形式意味論 (sail-x86) の模型で実行する。
//!
//! 模型は Sail から作った C++ で、`scripts/ci/sail-x86.sh` が `checks/sail-x86/driver.cpp` とつないだ実行ファイルにする。
//! 別のプロセスで動かし、頁は共有のファイルに、レジスタは標準入出力の記録に置く。

use std::ffi::OsStr;
use std::io::{Read as _, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::ptr::NonNull;

use crate::traced::{MAPS, State, Stop, X87State};

/// 模型が従う仕様書の作り手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Intel,
    Amd,
}

/// 頁の並びのバイト数の合計。
const LEN: usize = {
    let (mut len, mut index) = (0, 0);
    while index < MAPS.len() {
        len += MAPS[index].len;
        index += 1;
    }
    len
};

/// 記録の 64 ビットの欄の数 (driver.cpp の `Record`)。
const WORDS: usize = 16 + 4 + 32 + 3 + 5 + 16;

/// 命令を待っている模型のプロセス。
pub struct Sail {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    /// [`MAPS`] の順に並べた頁。
    pages: NonNull<u8>,
}

impl Sail {
    /// `program` (scripts/ci/sail-x86.sh が作る) を起こす。
    ///
    /// # Panics
    ///
    /// 共有の頁を作れないか、`program` を起こせなければ。
    #[must_use]
    pub fn new(program: &OsStr, vendor: Vendor) -> Sail {
        // SAFETY: 名前のない新しいファイルを作るだけ。exec した子にも同じ番号で渡る (MFD_CLOEXEC をつけない)。
        let file = unsafe { libc::memfd_create(c"sail-pages".as_ptr(), 0) };
        assert_ne!(file, -1, "memfd_create に失敗した");
        let len = libc::off_t::try_from(LEN).expect("頁は 40 KiB より小さい");
        // SAFETY: 上で作った自分のファイル。
        assert_eq!(unsafe { libc::ftruncate(file, len) }, 0);
        // SAFETY: 新しい共有のマッピングを求めるだけで、既存のメモリには触れない。
        let pages = unsafe { libc::mmap(std::ptr::null_mut(), LEN, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file, 0) };
        assert_ne!(pages, libc::MAP_FAILED, "mmap に失敗した");
        let vendor = match vendor {
            Vendor::Intel => "intel",
            Vendor::Amd => "amd",
        };
        let child = Command::new(program).arg(format!("/proc/self/fd/{file}")).arg(vendor).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
        // SAFETY: 自分のファイル。頁は対応づけが、子は写しの番号が持ち続ける。
        unsafe { libc::close(file) };
        let mut child = child.unwrap_or_else(|error| panic!("{} を起こせない: {error}", program.display()));
        let (input, output) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        Sail { child, input, output, pages: NonNull::new(pages.cast()).expect("mmap は null を返さない") }
    }

    /// 番目 `index` の頁の並び ([`MAPS`] の順) の内容。
    ///
    /// # Panics
    ///
    /// `index` が [`MAPS`] の外なら。
    pub fn page(&mut self, index: usize) -> &mut [u8] {
        let at: usize = MAPS[..index].iter().map(|map| map.len).sum();
        // SAFETY: この値が持つ共有の頁の中の範囲で、借用は `self` に結びつく。模型は step の間しか動かず、step は `&mut self` を取る。
        unsafe { std::slice::from_raw_parts_mut(self.pages.as_ptr().add(at), MAPS[index].len) }
    }

    /// `state` から一命令だけ進め、止まった後の状態を `state` に入れて、止まった理由を返す。
    ///
    /// # Panics
    ///
    /// 模型が終わるか、思わぬ例外で止まれば。
    pub fn step(&mut self, state: &mut State) -> Stop {
        let mut words = [0u64; WORDS];
        words[..16].copy_from_slice(&state.regs);
        words[16..20].copy_from_slice(&[state.rip, state.flags, state.fs_base, state.gs_base]);
        for (pair, value) in words[20..52].as_chunks_mut::<2>().0.iter_mut().zip(state.xmm) {
            *pair = [value as u64, (value >> 64) as u64];
        }
        words[52] = u64::from(state.mxcsr);
        let X87State { control, status, tags, opcode, ip, data, stack } = state.x87;
        words[55..60].copy_from_slice(&[u64::from(control), u64::from(status), u64::from(tags) | u64::from(opcode) << 32, ip, data]);
        for (pair, value) in words[60..].as_chunks_mut::<2>().0.iter_mut().zip(stack) {
            let mut slot = [0; 16];
            slot[..10].copy_from_slice(&value);
            let value = u128::from_le_bytes(slot);
            *pair = [value as u64, (value >> 64) as u64];
        }
        self.input.write_all(words.map(u64::to_le_bytes).as_flattened()).expect("模型が終わった");

        let mut bytes = [0u8; WORDS * 8];
        self.output.read_exact(&mut bytes).expect("模型が終わった");
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<8>().0) {
            *word = u64::from_le_bytes(*bytes);
        }
        state.regs.copy_from_slice(&words[..16]);
        [state.rip, state.flags, state.fs_base, state.gs_base] = [words[16], words[17], words[18], words[19]];
        for (pair, value) in words[20..52].as_chunks::<2>().0.iter().zip(&mut state.xmm) {
            *value = u128::from(pair[1]) << 64 | u128::from(pair[0]);
        }
        state.mxcsr = words[52] as u32;
        let mut stack = [[0; 10]; 8];
        for (pair, value) in words[60..].as_chunks::<2>().0.iter().zip(&mut stack) {
            value.copy_from_slice(&pair.map(u64::to_le_bytes).as_flattened()[..10]);
        }
        state.x87 =
            X87State { control: words[55] as u16, status: words[56] as u16, tags: words[57] as u8, opcode: (words[57] >> 32) as u16, ip: words[58], data: words[59], stack };
        // 例外の番号 (SDM Vol.3A の表 7-1)。
        match words[53] {
            0 => Stop::Divide,
            1 => Stop::Done,
            3 => Stop::Breakpoint,
            6 => Stop::Invalid,
            12 => Stop::Stack,
            13 => Stop::Protection,
            14 => Stop::Page(words[54]),
            16 | 19 => Stop::Float,
            vector => panic!("思わぬ例外 {vector}: {state:x?}"),
        }
    }
}

impl Drop for Sail {
    fn drop(&mut self) {
        // 自分の子を終わらせて待つ。既に終わっていれば、kill は何もしない。
        drop(self.child.kill());
        drop(self.child.wait());
        // SAFETY: 自分の共有の頁を外す。
        unsafe { libc::munmap(self.pages.as_ptr().cast(), LEN) };
    }
}
