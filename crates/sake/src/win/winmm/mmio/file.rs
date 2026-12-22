//! 開いた mmio のファイルの状態と、mmio の一つ一つの関数の進み方。
//!
//! 進み方 ([`Machine`]) はゲストのメモリにも手続きにも触れず、要ることを [`Want`] として頼む。頼んだことの答えを順に覚えて
//! ([`Answer`])、同じ関数を初めから進め直すと、答えのある所は通り過ぎて次に要ることを頼む。こうして、途中で呼び手の手続きや
//! ファイルの読み書きを待つ関数を、上から下への普通の手順として書ける。決まりは全て Windows 実機 (guest/mmiostep.golden・
//! guest/mmiofail.golden・guest/mmiowrite.golden・guest/mmiofile.golden・guest/mmioname.golden) で測った。

#[cfg(kani)]
mod proofs;

use crate::win::cases::WinmmCase;
use crate::win::error::WinError;

use super::chunk::{Chunk, Find, LIST, RIFF, beyond_parent, chunk_end};

/// mmio の関数の答え。
pub(super) const DONE: u32 = 0;
const INVALID_FLAG: u32 = 10;
pub(super) const FILE_NOT_FOUND: u32 = 0x101;
const CANNOT_CLOSE: u32 = 0x104;
const CANNOT_READ: u32 = 0x105;
const CANNOT_WRITE: u32 = 0x106;
const CANNOT_SEEK: u32 = 0x107;
const CANNOT_EXPAND: u32 = 0x108;
const CHUNK_NOT_FOUND: u32 = 0x109;
const UNBUFFERED: u32 = 0x10A;
/// 塊の終わりが 31 ビットに収まらない mmioAscend の答え (guest/mmiomem.golden の up.back・up.large・up.negative)。
const ASCEND_OUT_OF_RANGE: u32 = 0x110;
/// 数を返す関数の失敗。
pub(super) const FAILED: u32 = u32::MAX;

/// MMIOINFO の dwFlags: 入れ物を winmm が確保した (MMIO_ALLOCBUF)・書いたままの中身がある (MMIO_DIRTY)。
pub(super) const ALLOCATED: u32 = 0x1_0000;
pub(super) const DIRTY: u32 = 0x1000_0000;
/// mmioOpen の旗: 作る・完全な名前にする・消す・在るか調べる。
const CREATE: u32 = 0x1000;
const PARSE: u32 = 0x100;
const DELETE: u32 = 0x200;
const EXIST: u32 = 0x4000;
/// ファイルを開かずに終わる旗。
pub(super) const ASKING: u32 = PARSE | DELETE | EXIST;
/// mmioFlush の MMIO_EMPTYBUF、mmioAdvance の MMIO_WRITE、mmioClose の MMIO_FHOPEN。
const EMPTY_BUFFER: u32 = 0x10;
const FOR_WRITING: u32 = 1;
const KEEP_HANDLE: u32 = 0x10;
/// mmioCreateChunk の MMIO_CREATERIFF・MMIO_CREATELIST。
const CREATE_RIFF: u32 = 0x20;
const CREATE_LIST: u32 = 0x40;

/// 手続きへの知らせ: MMIOM_READ・MMIOM_WRITE・MMIOM_SEEK・MMIOM_OPEN・MMIOM_CLOSE・MMIOM_WRITEFLUSH。
const READ: u32 = 0;
const WRITE: u32 = 1;
const SEEK: u32 = 2;
const OPEN: u32 = 3;
const CLOSE: u32 = 4;
const WRITE_FLUSH: u32 = 5;
/// 位置の元: SEEK_SET・SEEK_CUR・SEEK_END。
const FROM_START: u32 = 0;
const FROM_HERE: u32 = 1;
const FROM_END: u32 = 2;

/// MMIOINFO の語の数。
pub(super) const INFO_WORDS: usize = 18;

/// 開いたファイルの状態 (MMIOINFO の欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct File {
    /// dwFlags。
    pub(super) flags: u32,
    /// fccIOProc。
    pub(super) code: u32,
    /// pIOProc。
    pub(super) procedure: u32,
    /// htask。
    pub(super) task: u32,
    /// cchBuffer。
    pub(super) size: u32,
    /// pchBuffer。
    pub(super) buffer: u32,
    /// pchNext。
    pub(super) next: u32,
    /// pchEndRead。
    pub(super) end_read: u32,
    /// pchEndWrite。
    pub(super) end_write: u32,
    /// lBufOffset (入れ物の先頭のファイルの中の位置)。
    pub(super) buffer_at: u32,
    /// lDiskOffset (手続きの今の位置)。
    pub(super) disk_at: u32,
    /// adwInfo。
    pub(super) info: [u32; 3],
}

impl File {
    /// MMIOINFO の語からの状態。
    ///
    /// # 契約
    /// - 後: 欄の順の語の状態 (wErrorRet・予約・hmmio は捨てる) @kani(winmm_mmio_info_words)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; _]) -> File)]
    pub(super) const fn from_words(words: [u32; INFO_WORDS]) -> File {
        let [flags, code, procedure, _, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, first, second, third, _, _, _] = words;
        File { flags, code, procedure, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, info: [first, second, third] }
    }

    /// 番号 `handle` の MMIOINFO の語 (wErrorRet と予約は 0)。
    ///
    /// # 契約
    /// - 後: 欄の順の語 @kani(winmm_mmio_info_words) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> [u32; _])]
    pub(super) const fn words(&self, handle: u32) -> [u32; INFO_WORDS] {
        let [first, second, third] = self.info;
        [
            self.flags, self.code, self.procedure, 0, self.task, self.size, self.buffer, self.next, self.end_read, self.end_write, self.buffer_at, self.disk_at, first, second, third, 0, 0, handle,
        ]
    }

    /// 呼び手が直に読み書きして進めた欄 (dwFlags・pchNext・pchEndRead・pchEndWrite) を取り込む。
    ///
    /// # 契約
    /// - 後: 四つの欄が `given` のもので、他は変わらない @kani(winmm_mmio_given_fields) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &File))]
    pub(super) const fn take(&mut self, given: &File) {
        self.flags = given.flags;
        self.next = given.next;
        self.end_read = given.end_read;
        self.end_write = given.end_write;
    }

    /// 入れ物の中の今の位置のファイルの中の位置。
    ///
    /// # 契約
    /// - 後: 入れ物の先頭の位置に、入れ物の中の位置を足したもの (32 ビットで回る) @kani(winmm_mmio_seek_inside)
    ///
    /// 篩型で絞らない: 欄はどの値でも (回る足し算だけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn position(&self) -> u32 {
        self.buffer_at.wrapping_add(self.next.wrapping_sub(self.buffer))
    }

    /// 入れ物を空にする: 今の位置を入れ物の先頭にする。
    ///
    /// # 契約
    /// - 後: 今の位置は変わらず、読める中身が無い @kani(winmm_mmio_seek_inside)
    /// - 変える: self
    const fn empty(&mut self) {
        self.buffer_at = self.position();
        self.next = self.buffer;
        self.end_read = self.buffer;
    }

    /// 位置 `target` が入れ物の読める中身の中 (終わりを含む) なら、そこへ移る。
    ///
    /// # 契約
    /// - 後: 中なら今の位置が `target` になって真、外なら何も変えずに偽 @kani(winmm_mmio_seek_inside) @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (符号つきで比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    fn move_inside(&mut self, target: u32) -> bool {
        let from = i64::from(self.buffer_at.cast_signed());
        let end = from.saturating_add(i64::from(self.end_read.wrapping_sub(self.buffer).cast_signed()));
        let wanted = i64::from(target.cast_signed());
        if wanted < from || wanted > end {
            return false;
        }
        self.next = self.buffer.wrapping_add(target.wrapping_sub(self.buffer_at));
        true
    }

    /// 入れ物を `buffer` の `size` バイトにする。
    ///
    /// # 契約
    /// - 後: 今の位置と読める中身の終わりが入れ物の先頭で、書ける終わりが入れ物の終わり @kani(winmm_mmio_seek_inside) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (回る足し算だけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    pub(super) const fn place(&mut self, buffer: u32, size: u32) {
        self.buffer = buffer;
        self.size = size;
        self.next = buffer;
        self.end_read = buffer;
        self.end_write = buffer.wrapping_add(size);
    }
}

/// ファイルの中身を持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Device {
    /// 入れ物そのもの ('MEM ')。
    Memory,
    /// kernel32 のファイル ('DOS ')。ハンドルは adwInfo の一つ目。
    Disk,
    /// 呼び手の手続き。
    Guest(u32),
}

/// 書くバイトの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// ゲストの番地から。
    Guest(u32),
    /// 0 のバイト (塊の詰め物)。
    Zero,
}

/// 名前のファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Opening {
    /// dwDesiredAccess。
    pub(super) access: u32,
    /// dwShareMode。
    pub(super) share: u32,
    /// 空のファイルを作る (CREATE_ALWAYS)。偽なら在るものを探して開く。
    pub(super) create: bool,
}

impl Opening {
    /// mmioOpen の旗 `flags` の開き方。
    ///
    /// # 契約
    /// - 後: 下の 2 ビットの 0 は読み、1 は書き、他は両方。0x70 の欄の 1 は共有しない、2 は読みだけ、3 は書きだけ、他は両方を許す @kani(winmm_mmio_opening) @test(sake::guests mmioname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(u32) -> Opening)]
    const fn of(flags: u32) -> Opening {
        const GENERIC_READ: u32 = 0x8000_0000;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const SHARE_READ: u32 = 1;
        const SHARE_WRITE: u32 = 2;
        let access = match flags & 3 {
            0 => GENERIC_READ,
            1 => GENERIC_WRITE,
            _ => GENERIC_READ | GENERIC_WRITE,
        };
        let share = match flags & 0x70 {
            0x10 => 0,
            0x20 => SHARE_READ,
            0x30 => SHARE_WRITE,
            _ => SHARE_READ | SHARE_WRITE,
        };
        Opening { access, share, create: flags & CREATE != 0 }
    }
}

/// kernel32 に頼むこと。名前を使うものは、開いている関数の名前を渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Disk {
    /// CreateFileA。答えはハンドル。
    Open(Opening),
    /// GetFileAttributesA。答えは属性。
    Attributes,
    /// DeleteFileA。答えは BOOL。
    Delete,
    /// GetFullPathNameA で名前の入れ物を書き換える。答えは長さ (0 は失敗)。
    FullName,
    /// ReadFile。答えは BOOL と読んだ数。
    Read {
        /// ハンドル。
        handle: u32,
        /// 読む先。
        to: u32,
        /// 数。
        count: u32,
    },
    /// WriteFile。答えは BOOL と書いた数。
    Write {
        /// ハンドル。
        handle: u32,
        /// 書く元。
        from: Source,
        /// 数。
        count: u32,
    },
    /// SetFilePointer。答えは位置。
    Seek {
        /// ハンドル。
        handle: u32,
        /// 動く量。
        offset: u32,
        /// 元。
        origin: u32,
    },
    /// CloseHandle。答えは BOOL。
    Close {
        /// ハンドル。
        handle: u32,
    },
}

/// 手続きへの知らせの一つ目の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum First {
    /// 値。
    Value(u32),
    /// 0 のバイトの番地。
    Zero,
    /// 開いている関数の名前。
    Name,
}

/// 進み方が頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    /// ゲストのバイトを写す。
    Copy {
        /// 写す先。
        to: u32,
        /// 写す元。
        from: Source,
        /// 数。
        count: u32,
    },
    /// 塊の欄を読む。答えは五つの語。
    Load {
        /// MMCKINFO の番地。
        at: u32,
    },
    /// 一つの語を書く。
    Store {
        /// 番地。
        at: u32,
        /// 値。
        value: u32,
    },
    /// 今の状態を MMIOINFO に書く。
    Tell {
        /// MMIOINFO の番地。
        at: u32,
    },
    /// プロセスのヒープから確保する。答えは番地 (取れなければ 0)。
    Allocate {
        /// 大きさ。
        size: u32,
    },
    /// 確保した入れ物を伸ばす。答えは番地 (取れなければ 0)。
    Resize {
        /// 番地。
        at: u32,
        /// 新しい大きさ。
        size: u32,
    },
    /// 確保した入れ物を放す。
    Free {
        /// 番地。
        at: u32,
    },
    /// 最後のエラーを変える。
    Error(WinError),
    /// 名前のファイルを探し、見つかった完全な名前を以後の名前にする。答えは見つかれば 1。
    Search,
    /// kernel32 に頼む。
    Disk(Disk),
    /// 呼び手の手続きを呼ぶ。答えは手続きの値と、返った後の状態。
    Message {
        /// 手続き。
        procedure: u32,
        /// 知らせ。
        message: u32,
        /// 一つ目の引数。
        first: First,
        /// 二つ目の引数。
        second: u32,
    },
}

/// 頼んだことの答え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Answer {
    /// 語。
    pub(super) words: [u32; 5],
    /// 手続きから返った後の状態。
    pub(super) file: Option<File>,
}

impl Answer {
    /// 一つの語の答え。
    ///
    /// # 契約
    /// - 後: 一つ目の語が `value` で、状態は変えない @kani(winmm_mmio_replay)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn(u32) -> Answer)]
    pub(super) const fn one(value: u32) -> Answer {
        Answer { words: [value, 0, 0, 0, 0], file: None }
    }

    /// 一つ目の語。
    ///
    /// # 契約
    /// - 後: 一つ目の語 @kani(winmm_mmio_replay)
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn value(&self) -> u32 {
        let [value, ..] = self.words;
        value
    }
}

/// 進み方が先へ行けない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// 答えの要ること。
    Want(Want),
    /// 今の状態から同じ関数をやり直す (塊を一つ飛ばした)。
    Again,
    /// 扱わない使い方。
    Refuse(WinmmCase),
}

/// 進み方の結果。
type Step<T> = Result<T, Stop>;

/// mmio の関数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    /// mmioOpen (手続きを決めた後)。
    Open {
        /// 名前があるか。
        named: bool,
    },
    /// mmioClose。
    Close {
        /// 旗。
        flags: u32,
    },
    /// mmioRead。
    Read {
        /// 読む先。
        to: u32,
        /// 数。
        count: u32,
    },
    /// mmioWrite。
    Write {
        /// 書く元。
        from: u32,
        /// 数。
        count: u32,
    },
    /// mmioSeek。
    Seek {
        /// 動く量。
        offset: u32,
        /// 元。
        origin: u32,
    },
    /// mmioFlush。
    Flush {
        /// 旗。
        flags: u32,
    },
    /// mmioSetBuffer。
    SetBuffer {
        /// 新しい入れ物。
        buffer: u32,
        /// 大きさ。
        size: u32,
    },
    /// mmioAdvance。
    Advance {
        /// 呼び手の MMIOINFO の番地と中身。
        given: Option<(u32, File)>,
        /// 旗。
        flags: u32,
    },
    /// mmioDescend。
    Descend {
        /// MMCKINFO の番地。
        at: u32,
        /// 親。
        parent: Option<Chunk>,
        /// 探し方。
        find: Find,
    },
    /// mmioAscend。
    Ascend {
        /// MMCKINFO の番地。
        at: u32,
        /// その中身。
        chunk: Chunk,
    },
    /// mmioCreateChunk。
    CreateChunk {
        /// MMCKINFO の番地。
        at: u32,
        /// 旗。
        flags: u32,
    },
    /// mmioSendMessage。
    Send {
        /// 知らせ。
        message: u32,
        /// 一つ目の引数。
        first: u32,
        /// 二つ目の引数。
        second: u32,
    },
}

/// 一つの関数の進み方: 今の状態と、覚えた答え。
#[derive(Debug)]
pub(super) struct Machine<'a> {
    /// 今の状態。
    pub(super) file: File,
    /// 中身を持つもの。
    device: Device,
    /// 覚えた答え。
    past: &'a [Answer],
    /// 次に使う答えの番号。
    at: usize,
}

impl<'a> Machine<'a> {
    /// 状態 `file` から、覚えた答え `past` で進める。
    ///
    /// # 契約
    /// - 後: 答えを一つも使っていない @kani(winmm_mmio_replay)
    pub(super) const fn new(file: File, device: Device, past: &'a [Answer]) -> Machine<'a> {
        Machine { file, device, past, at: 0 }
    }

    /// 関数 `operation` を進める。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること、やり直し、扱わない使い方なら [`Stop`]
    /// - 後: 関数の値 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 答えのある所まで進んで止まる (呼び手は初めの状態からやり直す)
    #[flux_rs::spec(fn(&mut Self, Operation) -> Result<u32, Stop>)]
    pub(super) fn run(&mut self, operation: Operation) -> Step<u32> {
        match operation {
            Operation::Open { named } => self.open(named),
            Operation::Close { flags } => self.close(flags),
            Operation::Read { to, count } => self.read(to, count),
            Operation::Write { from, count } => self.write(Source::Guest(from), count),
            Operation::Seek { offset, origin } => self.seek(offset, origin),
            Operation::Flush { flags } => self.flush(flags),
            Operation::SetBuffer { buffer, size } => self.set_buffer(buffer, size),
            Operation::Advance { given, flags } => self.advance(given, flags),
            Operation::Descend { at, parent, find } => self.descend(at, parent, find),
            Operation::Ascend { at, chunk } => self.ascend(at, chunk),
            Operation::CreateChunk { at, flags } => self.create_chunk(at, flags),
            Operation::Send { message, first, second } => self.tell(message, First::Value(first), second),
        }
    }

    /// 頼む。答えを覚えていればそれを使う。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ頼むことの [`Stop::Want`]
    /// - 後: 次の答え。手続きから返った状態があれば今の状態にする @kani(winmm_mmio_replay)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, Want) -> Result<Answer, Stop>)]
    fn ask(&mut self, want: Want) -> Step<Answer> {
        let answer = *self.past.get(self.at).ok_or(Stop::Want(want))?;
        self.at = self.at.saturating_add(1);
        if let Some(file) = answer.file {
            self.file = file;
        }
        Ok(answer)
    }

    /// 中身を持つものへ知らせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。メモリのファイルへの知らせは `MemoryFileMessage`
    /// - 後: 手続きの値。kernel32 のファイルは [`Machine::disk`] の値 @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    fn tell(&mut self, message: u32, first: First, second: u32) -> Step<u32> {
        match self.device {
            Device::Memory => Err(Stop::Refuse(WinmmCase::MemoryFileMessage)),
            Device::Disk => self.disk(message, first, second),
            Device::Guest(procedure) => Ok(self.ask(Want::Message { procedure, message, first, second })?.value()),
        }
    }

    /// kernel32 のファイルの手続き ('DOS ')。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。測っていない知らせは `OtherDiskMessage`
    /// - 後: 読み書きは数 (失敗は -1)、位置は新しい位置 (失敗は -1)、開く・閉じるは 0 か mmio のエラー。読み書きと位置は手続きの位置を動かす @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (kernel32 が決める)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    fn disk(&mut self, message: u32, first: First, second: u32) -> Step<u32> {
        let [handle, ..] = self.file.info;
        match (message, first) {
            (READ, First::Value(to)) => {
                let answer = self.ask(Want::Disk(Disk::Read { handle, to, count: second }))?;
                Ok(self.moved(answer))
            }
            (WRITE | WRITE_FLUSH, First::Value(from)) => {
                let answer = self.ask(Want::Disk(Disk::Write { handle, from: Source::Guest(from), count: second }))?;
                Ok(self.moved(answer))
            }
            (WRITE | WRITE_FLUSH, First::Zero) => {
                let answer = self.ask(Want::Disk(Disk::Write { handle, from: Source::Zero, count: second }))?;
                Ok(self.moved(answer))
            }
            (SEEK, First::Value(offset)) => {
                let at = self.ask(Want::Disk(Disk::Seek { handle, offset, origin: second }))?.value();
                if at != FAILED {
                    self.file.disk_at = at;
                }
                Ok(at)
            }
            (OPEN, First::Name | First::Value(_)) => self.disk_open(first == First::Name),
            (CLOSE, First::Value(flags)) => {
                if flags & KEEP_HANDLE != 0 || self.ask(Want::Disk(Disk::Close { handle }))?.value() != 0 {
                    Ok(DONE)
                } else {
                    Ok(CANNOT_CLOSE)
                }
            }
            (_, First::Value(_) | First::Zero | First::Name) => Err(Stop::Refuse(WinmmCase::OtherDiskMessage)),
        }
    }

    /// 読み書きの答え `answer` の数だけ手続きの位置を進める。
    ///
    /// # 契約
    /// - 後: 失敗なら -1 で動かず、他は数だけ進んで数 @kani(winmm_mmio_disk_moves) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Answer) -> u32)]
    const fn moved(&mut self, answer: Answer) -> u32 {
        let [succeeded, count, ..] = answer.words;
        if succeeded == 0 {
            return FAILED;
        }
        self.file.disk_at = self.file.disk_at.wrapping_add(count);
        count
    }

    /// kernel32 のファイルを開く。`named` は名前があるか (無ければ adwInfo の一つ目のハンドルを使う)。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 開ければ 0 でハンドルを adwInfo の一つ目に置く。渡されたハンドルは今の位置を尋ねるだけで、答えに関わらず 0。調べる・消す・完全な名前にする旗は開かずに答える。失敗は 0x101 @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<u32, Stop>)]
    fn disk_open(&mut self, named: bool) -> Step<u32> {
        let flags = self.file.flags;
        if !named {
            let [handle, ..] = self.file.info;
            self.file.disk_at = self.ask(Want::Disk(Disk::Seek { handle, offset: 0, origin: FROM_HERE }))?.value();
            return Ok(DONE);
        }
        if flags & EXIST != 0 {
            let attributes = self.ask(Want::Disk(Disk::Attributes))?.value();
            return Ok(if attributes == FAILED { FILE_NOT_FOUND } else { DONE });
        }
        if flags & DELETE != 0 {
            let deleted = self.ask(Want::Disk(Disk::Delete))?.value();
            return Ok(if deleted == 0 { FILE_NOT_FOUND } else { DONE });
        }
        if flags & PARSE != 0 {
            let length = self.ask(Want::Disk(Disk::FullName))?.value();
            return Ok(if length == 0 { FILE_NOT_FOUND } else { DONE });
        }
        let opening = Opening::of(flags);
        if !opening.create && self.ask(Want::Search)?.value() == 0 {
            return Ok(FILE_NOT_FOUND);
        }
        let handle = self.ask(Want::Disk(Disk::Open(opening)))?.value();
        if handle == FAILED {
            return Ok(FILE_NOT_FOUND);
        }
        let [first, ..] = &mut self.file.info;
        *first = handle;
        Ok(DONE)
    }

    /// mmioOpen: 入れ物を確保し、手続きへ知らせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。入れ物を確保できなければ `MmioBufferUnavailable`
    /// - 後: 開ければ 0 で、入れ物の先頭の位置が手続きの位置。手続きの 0 でない答えはそのまま返し、確保した入れ物を放す @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<u32, Stop>)]
    fn open(&mut self, named: bool) -> Step<u32> {
        const DEFAULT_BUFFER: u32 = 8192;
        let mut size = self.file.size;
        if self.file.flags & ALLOCATED != 0 && size == 0 {
            size = DEFAULT_BUFFER;
        }
        self.renew(self.file.buffer, size)?;
        if self.device == Device::Memory {
            self.file.end_read = self.file.end_write;
            return Ok(DONE);
        }
        let answer = self.tell(OPEN, if named { First::Name } else { First::Value(0) }, 0)?;
        if answer != DONE || self.file.flags & ASKING != 0 {
            self.release()?;
            return Ok(answer);
        }
        self.file.buffer_at = self.file.disk_at;
        Ok(DONE)
    }

    /// 入れ物を `buffer` の `size` バイトにする。`buffer` が NULL で大きさがあれば確保する。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。大きさが負か確保できなければ `MmioBufferUnavailable`
    /// - 後: 確保したときだけ MMIO_ALLOCBUF の旗が立つ @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (確保できなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<(), Stop>)]
    fn renew(&mut self, buffer: u32, size: u32) -> Step<()> {
        self.file.flags &= !ALLOCATED;
        let mut place = buffer;
        if buffer == 0 && size != 0 {
            if size.cast_signed() > 0 {
                place = self.ask(Want::Allocate { size })?.value();
            }
            if place == 0 {
                return Err(Stop::Refuse(WinmmCase::MmioBufferUnavailable));
            }
            self.file.flags |= ALLOCATED;
        }
        self.file.place(place, size);
        Ok(())
    }

    /// 確保した入れ物を放す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 確保した入れ物なら放して最後のエラーを 0 にし、旗を下ろす。呼び手の入れ物には触れない @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn release(&mut self) -> Step<()> {
        if self.file.flags & ALLOCATED != 0 {
            self.ask(Want::Free { at: self.file.buffer })?;
            self.ask(Want::Error(WinError::SUCCESS))?;
            self.file.flags &= !ALLOCATED;
        }
        Ok(())
    }

    /// 手続きの位置を入れ物の先頭の位置に合わせる。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 既に合っていれば何も知らせずに真。知らせの答えが -1 なら偽 @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Stop>)]
    fn align(&mut self) -> Step<bool> {
        if self.file.disk_at == self.file.buffer_at {
            return Ok(true);
        }
        Ok(self.tell(SEEK, First::Value(self.file.buffer_at), FROM_START)? != FAILED)
    }

    /// 手続きから入れ物を通さずに読むか書く。後の入れ物の位置は手続きの位置。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 手続きの答え。位置を合わせられなければ -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 引数はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, First, u32) -> Result<u32, Stop>)]
    fn direct(&mut self, message: u32, first: First, count: u32) -> Step<u32> {
        if !self.align()? {
            return Ok(FAILED);
        }
        let got = self.tell(message, first, count)?;
        self.file.buffer_at = self.file.disk_at;
        Ok(got)
    }

    /// 入れ物を手続きの中身で満たす (前の中身は無い)。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 読んだ数で、読める終わりがその分。失敗は -1 で変えない @test(sake::guests mmiostep::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    fn fill(&mut self) -> Step<u32> {
        if !self.align()? {
            return Ok(FAILED);
        }
        let got = self.tell(READ, First::Value(self.file.buffer), self.file.size)?;
        if got != FAILED {
            self.file.end_read = self.file.buffer.wrapping_add(got);
        }
        Ok(got)
    }

    /// mmioRead。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。入れ物のある、メモリでないファイルの負の数は `NegativeBufferedRead` (Windows では戻らない)
    /// - 後: 読んだ数。手続きの失敗は、写した後でも -1。メモリのファイルの負の数は 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiomem::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (負の数は拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    fn read(&mut self, to: u32, count: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        if !memory && self.file.buffer == 0 {
            return self.direct(READ, First::Value(to), count);
        }
        if count.cast_signed() < 0 {
            return if memory { Ok(0) } else { Err(Stop::Refuse(WinmmCase::NegativeBufferedRead)) };
        }
        let mut done = 0u32;
        loop {
            let left = count.saturating_sub(done);
            let part = left.min(span(self.file.next, self.file.end_read));
            if part != 0 {
                self.ask(Want::Copy { to: to.wrapping_add(done), from: Source::Guest(self.file.next), count: part })?;
                self.file.next = self.file.next.wrapping_add(part);
                done = done.saturating_add(part);
            }
            let left = count.saturating_sub(done);
            if left == 0 || memory {
                return Ok(done);
            }
            if self.write_back()? != DONE {
                return Ok(FAILED);
            }
            self.file.empty();
            if left > self.file.size {
                let got = self.direct(READ, First::Value(to.wrapping_add(done)), left)?;
                return Ok(if got == FAILED { FAILED } else { done.wrapping_add(got) });
            }
            match self.fill()? {
                FAILED => return Ok(FAILED),
                0 => return Ok(done),
                _ => {}
            }
        }
    }

    /// mmioWrite。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::grow`] の拒むもの
    /// - 後: 書いた数。負の数は -1。メモリのファイルに収まらなければ (伸ばせなければ) 何も書かずに -1。入れ物が一杯になれば手続きへ書き出し、失敗は写した分を残して -1 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (負の数は -1)
    #[flux_rs::spec(fn(&mut Self, Source, u32) -> Result<u32, Stop>)]
    fn write(&mut self, from: Source, count: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        if !memory && self.file.buffer == 0 {
            return self.direct(WRITE, source_from(from, 0), count);
        }
        if count.cast_signed() < 0 {
            return Ok(FAILED);
        }
        if memory {
            let room = span(self.file.next, self.file.end_write);
            if count > room && !self.grow(count.saturating_sub(room))? {
                return Ok(FAILED);
            }
        }
        let mut done = 0u32;
        loop {
            let part = count.saturating_sub(done).min(span(self.file.next, self.file.end_write));
            if part != 0 {
                self.ask(Want::Copy { to: self.file.next, from: advanced(from, done), count: part })?;
                self.file.next = self.file.next.wrapping_add(part);
                self.file.flags |= DIRTY;
                self.file.end_read = self.file.end_read.max(self.file.next);
                done = done.saturating_add(part);
            }
            let left = count.saturating_sub(done);
            if left == 0 {
                return Ok(done);
            }
            if self.write_back()? != DONE {
                return Ok(FAILED);
            }
            self.file.empty();
            if left > self.file.size {
                let got = self.direct(WRITE, source_from(from, done), left)?;
                return Ok(if got == FAILED { FAILED } else { done.wrapping_add(got) });
            }
        }
    }

    /// メモリのファイルを、`short` バイト足りないときに伸ばす。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。呼び手の入れ物を伸ばす指定は `GrowCallersBuffer` (Windows では壊れる)
    /// - 後: 伸ばす指定 (adwInfo の一つ目) が 0 なら偽。確保した入れ物なら指定と `short` の大きい方だけ伸び、最後のエラーが 0 で真。入れ物が NULL なら ERROR_NOT_ENOUGH_MEMORY で偽 @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 数はどの値でも (確保できなければ偽)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<bool, Stop>)]
    fn grow(&mut self, short: u32) -> Step<bool> {
        let [by, ..] = self.file.info;
        if by == 0 {
            return Ok(false);
        }
        if self.file.buffer == 0 {
            self.ask(Want::Error(WinError::NOT_ENOUGH_MEMORY))?;
            return Ok(false);
        }
        if self.file.flags & ALLOCATED == 0 {
            return Err(Stop::Refuse(WinmmCase::GrowCallersBuffer));
        }
        let size = self.file.size.checked_add(by.max(short)).filter(|size| size.cast_signed() > 0).ok_or(Stop::Refuse(WinmmCase::MmioBufferUnavailable))?;
        let (old, next) = (self.file.buffer, self.file.next);
        let buffer = self.ask(Want::Resize { at: old, size })?.value();
        if buffer == 0 {
            return Err(Stop::Refuse(WinmmCase::MmioBufferUnavailable));
        }
        self.ask(Want::Error(WinError::SUCCESS))?;
        self.file.place(buffer, size);
        self.file.next = buffer.wrapping_add(next.wrapping_sub(old));
        self.file.end_read = self.file.end_write;
        Ok(true)
    }

    /// mmioSeek。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 新しい位置。元が今なら今の位置から足し、終わりなら終わりから引き、知らない元は 0。読める中身の中なら入れ物の中で動き、外ならメモリのファイルは動かずに -1、他は書き出して入れ物を空にする (手続きは動かさない) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    fn seek(&mut self, offset: u32, origin: u32) -> Step<u32> {
        let memory = self.device == Device::Memory;
        let target = match origin {
            FROM_START => offset,
            FROM_HERE => self.file.position().wrapping_add(offset),
            FROM_END => {
                let end = if memory { self.file.buffer_at.wrapping_add(self.file.end_read.wrapping_sub(self.file.buffer)) } else { self.tell(SEEK, First::Value(0), FROM_END)? };
                if end == FAILED {
                    return Ok(FAILED);
                }
                end.wrapping_sub(offset)
            }
            _ => 0,
        };
        if self.file.move_inside(target) {
            return Ok(target);
        }
        if memory || self.write_back()? != DONE {
            return Ok(FAILED);
        }
        self.file.empty();
        self.file.buffer_at = target;
        Ok(target)
    }

    /// 書いたままの中身があれば手続きへ書き出す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: メモリのファイル、入れ物の無いファイル、書いたままの中身の無いファイルは 0。位置を合わせられないか書いた数が違えば 0x106 で旗を残し、他は旗を下ろして 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Stop>)]
    fn write_back(&mut self) -> Step<u32> {
        if self.device == Device::Memory || self.file.buffer == 0 || self.file.flags & DIRTY == 0 {
            return Ok(DONE);
        }
        self.file.end_read = self.file.end_read.max(self.file.next);
        if !self.align()? {
            return Ok(CANNOT_WRITE);
        }
        let count = self.file.end_read.wrapping_sub(self.file.buffer);
        if self.tell(WRITE_FLUSH, First::Value(self.file.buffer), count)? != count {
            return Ok(CANNOT_WRITE);
        }
        self.file.flags &= !DIRTY;
        Ok(DONE)
    }

    /// mmioFlush。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: [`Machine::write_back`] の答え。成功で MMIO_EMPTYBUF なら入れ物を空にする。メモリのファイルは何もせずに 0 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Stop>)]
    fn flush(&mut self, flags: u32) -> Step<u32> {
        let answer = self.write_back()?;
        if answer == DONE && flags & EMPTY_BUFFER != 0 && self.device != Device::Memory {
            self.file.empty();
        }
        Ok(answer)
    }

    /// mmioSetBuffer。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::renew`] の拒むもの
    /// - 後: 書き出して空にし (失敗は 0x106 で入れ物は前のまま)、確保した前の入れ物を放して、新しい入れ物にする。メモリのファイルは書き出さず、入れ物の先頭の位置を変えない @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (確保できなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    fn set_buffer(&mut self, buffer: u32, size: u32) -> Step<u32> {
        let answer = self.flush(EMPTY_BUFFER)?;
        if answer != DONE {
            return Ok(answer);
        }
        self.release()?;
        self.renew(buffer, size)?;
        Ok(DONE)
    }

    /// mmioAdvance。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること。[`Machine::grow`] の拒むもの
    /// - 後: 入れ物が無ければ 0x10A。呼び手の MMIOINFO の進めた欄を取り込み、書き出して入れ物を今の位置へ進め、MMIO_WRITE でなければ満たす (終わりでも 0)。成功なら今の状態を呼び手の MMIOINFO へ書く。メモリのファイルは読みなら 0x105、書きなら伸ばせれば 0、伸ばせなければ 0x108 @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiowrite::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, Option<(u32, File)>, u32) -> Result<u32, Stop>)]
    fn advance(&mut self, given: Option<(u32, File)>, flags: u32) -> Step<u32> {
        if self.device != Device::Memory && self.file.buffer == 0 {
            return Ok(UNBUFFERED);
        }
        if let Some((_, given)) = &given {
            self.file.take(given);
        }
        let writing = flags & FOR_WRITING != 0;
        if self.device == Device::Memory {
            if !writing {
                return Ok(CANNOT_READ);
            }
            if !self.grow(0)? {
                return Ok(CANNOT_EXPAND);
            }
        } else {
            let answer = self.flush(EMPTY_BUFFER)?;
            if answer != DONE {
                return Ok(answer);
            }
            if !writing && self.fill()? == FAILED {
                return Ok(CANNOT_READ);
            }
        }
        if let Some((at, _)) = given {
            self.ask(Want::Tell { at })?;
        }
        Ok(DONE)
    }

    /// mmioDescend: 塊の頭を一つ読み、探すものなら降りる。違えば飛ばしてやり直す。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること、塊を飛ばした後の [`Stop::Again`]。飛ばす塊の終わりが 31 ビットを越えれば `SkippedChunkOutOfRange`
    /// - 後: 降りれば 0 で、塊の名前・大きさ・種類・中身の位置を書く。頭を読み切れないか親の終わりより後ろなら 0x109、飛ばせなければ 0x107 @test(sake::guests mmiomem::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32, Option<Chunk>, Find) -> Result<u32, Stop>)]
    fn descend(&mut self, at: u32, parent: Option<Chunk>, find: Find) -> Step<u32> {
        if self.read(at, HEADER_LEN)? != HEADER_LEN {
            return Ok(CHUNK_NOT_FOUND);
        }
        let offset = self.file.position();
        self.ask(Want::Store { at: at.wrapping_add(OFFSET_AT), value: offset })?;
        if parent.is_some_and(|parent| beyond_parent(offset, parent)) {
            return Ok(CHUNK_NOT_FOUND);
        }
        let [id, ..] = self.ask(Want::Load { at })?.words;
        if id == RIFF || id == LIST {
            if self.read(at.wrapping_add(FORM_AT), FORM_LEN)? != FORM_LEN {
                return Ok(CHUNK_NOT_FOUND);
            }
        } else {
            self.ask(Want::Store { at: at.wrapping_add(FORM_AT), value: 0 })?;
        }
        let chunk = Chunk::from_words(self.ask(Want::Load { at })?.words);
        if find.accepts(chunk.id, chunk.form) {
            return Ok(DONE);
        }
        let end = chunk_end(offset, chunk.size).ok_or(Stop::Refuse(WinmmCase::SkippedChunkOutOfRange))?;
        if self.seek(end, FROM_START)? == FAILED {
            return Ok(CANNOT_SEEK);
        }
        Err(Stop::Again)
    }

    /// mmioAscend。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: mmioCreateChunk で作った塊は、今の位置までを大きさとして (奇数なら 0 を一つ足し)、前の大きさと違えば塊の頭へ書いて戻る。今の位置が中身より前か、書けなければ 0x106。他の塊は塊の後へ動き、動けなければ 0x107、終わりが 31 ビットを越えれば 0x110 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    #[flux_rs::spec(fn(&mut Self, u32, Chunk) -> Result<u32, Stop>)]
    fn ascend(&mut self, at: u32, chunk: Chunk) -> Step<u32> {
        if chunk.flags & DIRTY == 0 {
            let Some(end) = chunk_end(chunk.offset, chunk.size) else { return Ok(ASCEND_OUT_OF_RANGE) };
            return Ok(if self.seek(end, FROM_START)? == FAILED { CANNOT_SEEK } else { DONE });
        }
        let Some(size) = written_size(self.file.position(), chunk.offset) else { return Ok(CANNOT_WRITE) };
        if size & 1 != 0 && self.write(Source::Zero, 1)? != 1 {
            return Ok(CANNOT_WRITE);
        }
        if size == chunk.size {
            return Ok(DONE);
        }
        let end = self.file.position();
        self.ask(Want::Store { at: at.wrapping_add(SIZE_AT), value: size })?;
        let size_place = chunk.offset.wrapping_sub(FORM_LEN);
        if self.seek(size_place, FROM_START)? == FAILED || self.write(Source::Guest(at.wrapping_add(SIZE_AT)), FORM_LEN)? != FORM_LEN {
            return Ok(CANNOT_WRITE);
        }
        self.seek(end, FROM_START)?;
        Ok(DONE)
    }

    /// mmioCreateChunk。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 知らない旗は何もせずに 10。RIFF か LIST の旗なら塊の名前を書き換え、中身の位置を書いてから、頭 (RIFF と LIST は種類も) を一度に書く。書き切れなければ 0x106、他は塊に MMIO_DIRTY を立てて 0 @test(sake::guests mmiowrite::the_default_host_matches_windows) @test(sake::guests mmiostep::the_default_host_matches_windows) @test(sake::guests mmiofail::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 番地と旗はどの値でも (知らない旗は 10)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Stop>)]
    fn create_chunk(&mut self, at: u32, flags: u32) -> Step<u32> {
        if flags & !(CREATE_RIFF | CREATE_LIST) != 0 {
            return Ok(INVALID_FLAG);
        }
        let id = if flags & CREATE_RIFF != 0 {
            Some(RIFF)
        } else if flags & CREATE_LIST != 0 {
            Some(LIST)
        } else {
            None
        };
        if let Some(id) = id {
            self.ask(Want::Store { at, value: id })?;
        }
        let offset = self.file.position().wrapping_add(HEADER_LEN);
        self.ask(Want::Store { at: at.wrapping_add(OFFSET_AT), value: offset })?;
        let len = if id.is_some() { HEADER_LEN.saturating_add(FORM_LEN) } else { HEADER_LEN };
        if self.write(Source::Guest(at), len)? != len {
            return Ok(CANNOT_WRITE);
        }
        self.ask(Want::Store { at: at.wrapping_add(FLAGS_AT), value: DIRTY })?;
        Ok(DONE)
    }

    /// mmioClose。
    ///
    /// # 契約
    /// - 拒む: 答えの要ること
    /// - 後: 書き出せなければ 0x106、手続きの 0 でない答えはそのまま返す (どちらもファイルは開いたまま)。他は確保した入れ物を放して 0 @test(sake::guests mmiofail::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中の答えまで進む
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Stop>)]
    fn close(&mut self, flags: u32) -> Step<u32> {
        let mut answer = self.write_back()?;
        if answer == DONE && self.device != Device::Memory {
            answer = self.tell(CLOSE, First::Value(flags), 0)?;
        }
        if answer == DONE {
            self.release()?;
        }
        Ok(answer)
    }
}

/// 塊の頭 (名前と大きさ) と、RIFF・LIST の種類の長さ。
const HEADER_LEN: u32 = 8;
const FORM_LEN: u32 = 4;
/// MMCKINFO の cksize・fccType・dwDataOffset・dwFlags の位置。
const SIZE_AT: u32 = 4;
const FORM_AT: u32 = 8;
const OFFSET_AT: u32 = 12;
pub(super) const FLAGS_AT: u32 = 16;

/// 番地 `from` から `to` までの数 (`to` が前なら 0)。
///
/// # 契約
/// - 後: `to` が後ろなら差、他は 0 @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 番地はどの値でも (前なら 0)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn span(from: u32, to: u32) -> u32 {
    to.saturating_sub(from)
}

/// 今の位置 `position` までの、中身が `offset` から始まる塊の大きさ。
///
/// # 契約
/// - 拒む: 位置が中身より前なら `None` (guest/mmiowrite.golden の tight.before.ascend)
/// - 後: 中身の始まりからの数 @kani(winmm_mmio_spans) @test(sake::guests mmiowrite::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (符号つきで比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
const fn written_size(position: u32, offset: u32) -> Option<u32> {
    if position.cast_signed() < offset.cast_signed() { None } else { Some(position.wrapping_sub(offset)) }
}

/// 書く元 `from` の `by` バイト先。
///
/// # 契約
/// - 後: 番地は `by` だけ先、0 のバイトはそのまま @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
#[flux_rs::spec(fn(Source, u32) -> Source)]
const fn advanced(from: Source, by: u32) -> Source {
    match from {
        Source::Guest(at) => Source::Guest(at.wrapping_add(by)),
        Source::Zero => Source::Zero,
    }
}

/// 書く元 `from` の `by` バイト先を、手続きの一つ目の引数にする。
///
/// # 契約
/// - 後: 番地は値、0 のバイトは 0 のバイトの番地 @kani(winmm_mmio_spans)
///
/// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
#[flux_rs::spec(fn(Source, u32) -> First)]
const fn source_from(from: Source, by: u32) -> First {
    match advanced(from, by) {
        Source::Guest(at) => First::Value(at),
        Source::Zero => First::Zero,
    }
}
