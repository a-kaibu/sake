//! 読み書き: 記述子と、ゲストのメモリの範囲の間で写す。

mod limits;
mod map;
mod corefilter;
mod name;
mod peers;
mod positioned;
mod read;
mod remote;
mod special;
mod write;

use sake_core::host::{Clock, Console, Control, Stream};
use sake_files::Process;
use sake_files::store::Store;
use sake_files::Device;
use sake_guestmem::region::Region;

use crate::calls::{Piece, Service};
use crate::input::Input;
use crate::mman::{Direction, FileMap, Failure, Mapping};

/// sendfile の写す元の内容。
enum Source {
    /// 置き場所のファイル。
    Kept,
    /// 内容を作る装置。
    Device(Device),
    /// OS の層が作った `/proc` のファイルの内容。
    Told(Vec<u8>),
}

/// readv・writev の並びの数の上限 (UIO_MAXIOV)。
const VECTOR_LIMIT: u32 = 1024;
/// パイプが一度に写す長さ。途中で触れられない番地に当たると、写し終えたこの長さの倍数だけが転送される。
const PIPE_PIECE: usize = 4096;
/// 数を数える口の、読み書き一つの長さ。
const COUNT_LEN: u64 = 8;
/// ファイルを一度に写す長さ。
const FILE_PIECE: usize = 1 << 16;
/// `O_LARGEFILE` の無い記述子で届く、最も大きい位置 (MAX_NON_LFS)。
pub(super) const SMALL_END: i64 = 0x7FFF_FFFF;

/// 書ける記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sink {
    /// 装置。
    Device(Device),
    /// 標準出力か標準エラー。
    Host(Stream),
    /// ファイルか、ゲストの作ったパイプ。
    File,
    /// プロセスの名前 (`/proc/<番号>/comm`)。
    Name(Process),
    /// `/proc/<番号>/uid_map` などへ。
    IdMap(Process, sake_files::IdFile),
    /// `/proc/<番号>/timens_offsets` へ。
    TimeOffsets(Process),
    /// `/proc/<番号>/coredump_filter` へ。
    CoreFilter(Process),
}

/// 集めたゲストの内容。
pub(super) struct Gathered {
    pub(super) data: Vec<u8>,
    /// 途中で触れられない番地に当たらなかったか。
    pub(super) whole: bool,
}

/// 頼まれた長さの合計。
pub(super) fn asked(pieces: &[Piece]) -> u64 {
    pieces.iter().fold(0, |sum, (_, len)| sum.saturating_add(*len))
}

/// 位置 `at` から `count` バイトの終わりが、64 ビットの位置に収まるか。
///
/// # 契約
/// - 後: 長さと、和が、符号つきの 64 ビットに収まれば真 @test(transfers_end_within_the_positions_as_linux)
fn fits(at: i64, count: u64) -> bool {
    i64::try_from(count).is_ok_and(|count| at.checked_add(count).is_some())
}

/// 写し終えた `done` バイトのうち、パイプが転送したことにする長さ (塊の倍数)。
#[flux_rs::spec(fn(usize[@n]) -> usize{v: v <= n})]
const fn whole_pieces(done: usize) -> usize {
    done.saturating_sub(done % PIPE_PIECE)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// mmap2(2) と mmap(2)。普通のファイルの `MAP_PRIVATE` と読むだけの `MAP_SHARED` は内容を読んで置き、他は [`ProcessMemory::map`] が決める。
    ///
    /// # 契約
    /// - 拒む: [`ProcessMemory::map`] と [`Service::map_regular`] と同じ
    /// - 後: 対応づけた番地 @test(file_mappings_match_linux)
    pub(super) fn map_memory(&mut self, request: FileMap) -> Result<u64, Failure> {
        if !request.anonymous()
            && let Ok(number) = self.disk.files.ring_of(request.descriptor.cast_signed())
        {
            return self.map_queue(number, request);
        }
        let file = self.mappable(request.descriptor, request.offset);
        if matches!(file, Some(Direction::Regular { .. })) {
            match request.mapping() {
                Mapping::PrivateFile => return self.map_regular(request),
                Mapping::SharedFile => return self.map_shared(request),
                Mapping::Other => {}
            }
        }
        let FileMap { at, len, bits, flags, .. } = request;
        self.memory.map(at, len, bits, flags, file)
    }
}
