//! zlib の流れ (RFC 1950) を解く。解読は zlib-rs (zlib と同じ順に読む) で、ここは切れ目と出すバイトの数を数える。
//!
//! 壊れた流れをどこまで解くかは、Windows の PNG の読み手が使う zlib の inflate の順と同じになる: 頼まれたバイトを出し切った後も、
//! 次のバイトを出す手前までは読み進めて誤りを見つける。

use sake_num::{Absent, OrAbsent as _};
use zlib_rs::{Inflate, InflateFlush, Status};

/// 流れの終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// 終わりの印と検査の数まで読んだ。
    Whole,
    /// 頼まれた数のバイトを出して、まだ続く。
    More,
    /// 途中でデータが無くなった。
    Cut,
    /// 流れの決まりに合わない。誤りを見つけるまでに読んだ、データのバイト数を持つ。
    Bad(usize),
}

/// 解いた流れ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Flow {
    /// 中身。
    pub(super) data: Vec<u8>,
    /// データの切れ目ごとの、そこまでのデータだけで出せる中身のバイト数。通り過ぎた切れ目の分だけ並ぶ。
    pub(super) seams: Vec<usize>,
    /// 終わり方。
    pub(super) end: End,
}

/// 一度に受け取る中身のバイト数。
const CHUNK: usize = 0x1_0000;
/// 見出しの窓の大きさの上限 (2 の何乗か)。
const WINDOW: u8 = 15;

/// 少しずつ届く流れから出せる中身のバイト数を、数え続ける。中身は捨てる。
///
/// 覚えているのは解き器の途中の状態だけで、同じデータを渡し直せば同じ答えになる。写すと初めの状態になる。
#[derive(Default)]
pub struct Tally {
    /// 解き器。初めて数えるまで作らない。
    stream: Option<Inflate>,
    /// 解き器に渡し終えたバイト数。
    fed: usize,
    /// 出せた中身のバイト数。
    made: usize,
    /// 流れの決まりに合わない所があったか。
    broken: bool,
}

/// 新しい解き器。
///
/// # 契約
/// - 後: zlib の見出しから読む解き器 @test(a_tally_counts_what_a_whole_stream_makes)
fn fresh() -> Inflate {
    Inflate::new(true, WINDOW)
}

impl Clone for Tally {
    fn clone(&self) -> Tally {
        Tally::default()
    }
}

impl std::fmt::Debug for Tally {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tally").field("fed", &self.fed).field("made", &self.made).finish_non_exhaustive()
    }
}

impl Tally {
    /// これまでのデータの後に続きが付いた `data` で、出せる中身のバイト数。流れの決まりに合わなければ `None`。
    ///
    /// # 契約
    /// - 前: `data` は前に渡したデータで始まる @caller
    /// - 後: 一度に解いたときと同じバイト数 @test(a_tally_counts_what_a_whole_stream_makes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    pub fn reach(&mut self, data: &[u8]) -> Option<usize> {
        let stream = self.stream.get_or_insert_with(fresh);
        let mut chunk = vec![0; CHUNK];
        while !self.broken {
            let (before_in, before_out) = (stream.total_in(), stream.total_out());
            let input = data.get(self.fed..).absent(Absent::PastEnd, &[]);
            let status = stream.decompress(input, &mut chunk, InflateFlush::NoFlush);
            let moved = (stream.total_in().saturating_sub(before_in), stream.total_out().saturating_sub(before_out));
            let (Ok(took), Ok(made)) = (usize::try_from(moved.0), usize::try_from(moved.1)) else {
                self.broken = true;
                break;
            };
            self.fed = self.fed.saturating_add(took);
            self.made = self.made.saturating_add(made);
            match status {
                Ok(Status::StreamEnd) => break,
                Err(_) => self.broken = true,
                Ok(Status::Ok | Status::BufError) => {
                    if took == 0 && made == 0 {
                        break;
                    }
                }
            }
        }
        if self.broken { None } else { Some(self.made) }
    }
}

/// 流れを解く。`want` バイトを出したら、次のバイトを出す手前で止まる。`seams` は、小さい順のデータの切れ目。
///
/// # 契約
/// - 後: `want` バイトまでの中身と、切れ目ごとの出せたバイト数と、終わり方 @test(streams_match_the_reference) @test(broken_streams_tell_where_they_break)
///
/// 篩型で絞らない: データはどのバイト列でも
pub(super) fn inflate(data: &[u8], seams: &[usize], want: usize) -> Flow {
    let mut stream = fresh();
    let mut chunk = vec![0; CHUNK];
    let mut flow = Flow { data: Vec::new(), seams: Vec::new(), end: End::Cut };
    let mut cuts = seams.iter().map(|&seam| seam.min(data.len()));
    let mut stop = cuts.next().absent(Absent::PastEnd, data.len());
    let mut read = 0_usize;
    loop {
        let room = want.saturating_sub(flow.data.len()).min(chunk.len());
        let (before_in, before_out) = (stream.total_in(), stream.total_out());
        let input = data.get(read..stop).absent(Absent::PastEnd, &[]);
        let output = chunk.get_mut(..room).absent(Absent::PastEnd, &mut []);
        let status = stream.decompress(input, output, InflateFlush::NoFlush);
        // 一度の読み書きは渡した長さを超えないので、番地の幅に収まる。収まらなければ、この先は読めない。
        let moved = (stream.total_in().saturating_sub(before_in), stream.total_out().saturating_sub(before_out));
        let (Ok(took), Ok(made)) = (usize::try_from(moved.0), usize::try_from(moved.1)) else {
            flow.end = End::Bad(read);
            return flow;
        };
        read = read.saturating_add(took);
        flow.data.extend_from_slice(chunk.get(..made).absent(Absent::PastEnd, &[]));
        match status {
            Ok(Status::StreamEnd) => {
                flow.end = End::Whole;
                return flow;
            }
            // 辞書を求める流れと、置き場の確保の失敗も、ここから先を読めない。
            Err(_) => {
                flow.end = End::Bad(read);
                return flow;
            }
            Ok(Status::Ok | Status::BufError) => {}
        }
        if took > 0 || made > 0 {
            continue;
        }
        let full = flow.data.len() >= want;
        if read < stop || stop >= data.len() {
            flow.end = if full { End::More } else { End::Cut };
            return flow;
        }
        flow.seams.push(flow.data.len());
        stop = cuts.next().absent(Absent::PastEnd, data.len());
    }
}
