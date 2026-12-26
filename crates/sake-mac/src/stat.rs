//! `stat64` の系と `utimes` の系が読み書きする、ゲストの形。

use sake_files::{Kind, Shown, Stamp, Stat, Time, Times, Touch};

/// `struct stat` (64 ビットの inode 番号) の大きさ。
const SIZE: usize = 144;
/// 木の中のものの `st_dev` (比べるためだけの値)。
const DEVICE: u32 = 0x0100_0004;
/// 一つのボリュームの塊 (`st_blksize`)。
const BLOCK: u32 = 4096;
/// パイプの入れ物の大きさ (`PIPE_SIZE`)。確かめた長さ (512 バイト) までは、広がらない。
const PIPE: u32 = 16384;

/// パイプの `st_mode` (XNU の `pipe_stat` は、いつも利用者とグループが読み書きできると答える)。
const PIPE_MODE: u16 = 0o010_660;

/// `struct stat` に書くもの。
struct Fields {
    device: u32,
    mode: u16,
    links: u64,
    number: u64,
    user: u32,
    group: u32,
    times: Times,
    size: u64,
    blocks: u64,
    block: u32,
}

impl Fields {
    /// ゲストの並び。並びに入らない数があれば `None`。
    fn bytes(&self) -> Option<Vec<u8>> {
        let mut data = Vec::with_capacity(SIZE);
        data.extend_from_slice(&self.device.to_le_bytes());
        data.extend_from_slice(&self.mode.to_le_bytes());
        data.extend_from_slice(&u16::try_from(self.links).ok()?.to_le_bytes());
        data.extend_from_slice(&self.number.to_le_bytes());
        data.extend_from_slice(&self.user.to_le_bytes());
        data.extend_from_slice(&self.group.to_le_bytes());
        // st_rdev と、その後ろの隙間
        data.extend_from_slice(&[0; 8]);
        for Time { seconds, nanos } in [self.times.accessed, self.times.modified, self.times.changed, self.times.born] {
            data.extend_from_slice(&seconds.to_le_bytes());
            data.extend_from_slice(&u64::from(nanos).to_le_bytes());
        }
        data.extend_from_slice(&self.size.to_le_bytes());
        data.extend_from_slice(&self.blocks.to_le_bytes());
        data.extend_from_slice(&self.block.to_le_bytes());
        // st_flags・st_gen・st_lspare・st_qspare
        data.resize(SIZE, 0);
        Some(data)
    }
}

/// 木の中のものの `struct stat`。
///
/// # 契約
/// - 後: XNU の並び。並びに入らない数があれば `None` @test(sake-mac::calls calls::stat_and_times_reach_the_guest)
pub(crate) fn node(stat: Stat) -> Option<Vec<u8>> {
    let (kind, blocks) = match stat.kind {
        Kind::Directory => (0o040_000, 0),
        // (APFS は、書かれた塊だけに場所を取る。`st_blocks` は 512 バイトで数える)
        Kind::File => (0o100_000, stat.held / 512),
        Kind::Link => (0o120_000, 0),
        Kind::Device(_) => (0o020_000, 0),
        Kind::Fifo => (0o010_000, 0),
        Kind::Socket => (0o140_000, 0),
    };
    Fields { device: DEVICE, mode: kind | stat.mode, links: stat.links, number: stat.number, user: stat.owner.user, group: stat.owner.group, times: stat.times, size: stat.size, blocks, block: BLOCK }.bytes()
}

/// パイプの `struct stat` (XNU の `pipe_stat`)。`times` はこの端の時刻、`owner` は呼んだ利用者。
///
/// # 契約
/// - 後: XNU の並び。パイプでなければ `None` @test(sake-mac::calls calls::stat_and_times_reach_the_guest)
pub(crate) fn pipe(shown: Shown, times: Times, (user, group): (u32, u32)) -> Option<Vec<u8>> {
    let Shown::Pipe { number, waiting, .. } = shown else {
        return None;
    };
    let size = sake_mem::guest::len64(waiting);
    Fields { device: 0, mode: PIPE_MODE, links: 0, number, user, group, times, size, blocks: size.div_ceil(u64::from(PIPE)), block: PIPE }.bytes()
}

/// 標準入力 (別のプロセスが書くパイプ) の `struct stat`。`waiting` が入れ物より多ければ `None`。
///
/// # 契約
/// - 後: XNU の並び @test(sake-mac::calls calls::standard_input_is_read_as_on_macos)
pub(crate) fn input(waiting: u64, times: Times, (user, group): (u32, u32)) -> Option<Vec<u8>> {
    let block = u64::from(PIPE);
    if waiting > block {
        return None;
    }
    Fields { device: 0, mode: PIPE_MODE, links: 0, number: 0, user, group, times, size: waiting, blocks: waiting.div_ceil(block), block: PIPE }.bytes()
}

/// 標準出力と標準エラー出力 (別のプロセスが読むパイプ) の `struct stat`。
///
/// # 契約
/// - 後: XNU の並び @test(sake-mac::calls calls::standard_output_answers_as_on_macos)
pub(crate) fn output(times: Times, owner: (u32, u32)) -> Option<Vec<u8>> {
    input(0, times, owner)
}

/// `utimes` の二つの `struct timeval` (読んだ時刻、変えた時刻)。
///
/// # 契約
/// - 後: マイクロ秒 (32 ビット) がどの数でも、秒とナノ秒に直す。ナノ秒の 64 ビットに収まる所で止まる @test(sake-mac::calls calls::stat_and_times_reach_the_guest)
///
/// 篩型で絞らない: どのバイトの並びでも
pub(crate) fn touch(timevals: [[u8; 16]; 2]) -> Touch {
    let [accessed, modified] = timevals.map(|[a, b, c, d, e, f, g, h, i, j, k, l, ..]| {
        let seconds = i64::from_le_bytes([a, b, c, d, e, f, g, h]);
        let micros = i32::from_le_bytes([i, j, k, l]);
        let nanos = seconds.saturating_mul(1_000_000_000).saturating_add(i64::from(micros).saturating_mul(1000));
        // (余りは 10 億より小さいので、必ず入る)
        let [w, x, y, z, ..] = nanos.rem_euclid(1_000_000_000).to_le_bytes();
        let within = u32::from_le_bytes([w, x, y, z]);
        Stamp::At(Time { seconds: nanos.div_euclid(1_000_000_000), nanos: within })
    });
    Touch { accessed, modified }
}

#[cfg(test)]
mod tests;
