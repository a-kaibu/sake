//! IWICStream の Read・Write・Seek・Stat。流れを実際に読み書きするのは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。Stat は旗を見ず、名前はいつも NULL。

use sake_core::end::Broken;
use sake_num::Halves;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, Offset, SeekOrigin};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Flow;
use super::calls::{Flows, flow_of};
use crate::answering::{Stop, given, settled};
use crate::refusal::Refusal;
use crate::seek::Origin;

#[cfg(test)]
mod tests;

/// 流れの読み書きの殻への頼み。`this` は IWICStream の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 今の位置から `count` バイトまでを読み、位置を進める。
    Pull {
        /// 流れ。
        this: u32,
        /// 読むバイト数。
        count: u32,
    },
    /// 番地 `from` の `count` バイトを書き、位置を進める。
    Push {
        /// 流れ。
        this: u32,
        /// 書く中身。
        from: Va,
        /// バイト数。
        count: u32,
    },
    /// 位置を動かす。
    Go {
        /// 流れ。
        this: u32,
        /// 起点。
        origin: Origin,
        /// 移動量。
        by: i64,
    },
    /// 流れがそのまま重なる ole32 の流れの今の位置。
    Outer {
        /// 流れ。
        this: u32,
    },
    /// 流れの大きさと、時刻を持つか。
    Extent {
        /// 流れ。
        this: u32,
    },
}

/// [`Wanted`] の済み方。読み書きの失敗は、殻がそのまま答える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 読んだ中身。
    Pulled(Vec<u8>),
    /// 書いた数。
    Pushed(u32),
    /// 動いた後の位置。動けなければ失敗の HRESULT。
    Went(Result<u64, u32>),
    /// ole32 の流れの位置。重ならなければ `None`。
    Outer(Option<u64>),
    /// 大きさと、ファイルの上の流れならファイルの時刻。
    Extent(u64, Option<Times>),
}

/// ファイルの時刻 (FILETIME)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 書いた時刻。
    pub written: u64,
    /// 作った時刻。
    pub created: u64,
    /// 触れた時刻。
    pub accessed: u64,
}

/// 流れの STATSTG `status` に、mtime・ctime・atime の順の時刻を入れる。
fn stamped(mut status: [u8; sake_ole32_core::stat::STATSTG], times: Times) -> [u8; sake_ole32_core::stat::STATSTG] {
    // mtime は 16 バイト目から。
    let words = status.as_chunks_mut::<8>().0.iter_mut().skip(2);
    for (word, time) in words.zip([times.written, times.created, times.accessed]) {
        *word = time.to_le_bytes();
    }
    status
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 読んだ中身を `buffer` へ書き、数を `done` へ書く。
    Read {
        /// 置き場。
        buffer: Va,
        /// 数の出力先。
        done: Va,
    },
    /// 書いた数を `done` へ書く。
    Wrote {
        /// 数の出力先。
        done: Va,
    },
    /// 動いた後の位置を `out` へ書く。
    Sought {
        /// 流れ。
        this: u32,
        /// 位置の出力先。
        out: Va,
    },
    /// 動けなかった流れの今の位置を `out` へ書き、`code` を答える。
    Stuck {
        /// 位置の出力先。
        out: Va,
        /// 答え。
        code: u32,
    },
    /// STATSTG を `out` へ書く。
    Stat {
        /// 出力先。
        out: Va,
    },
}

/// 流れの方法の借りる状態。
pub struct State<'a> {
    /// 中の流れ。
    pub flows: &'a dyn Flows,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?))
}

/// 出力先 `out` が NULL でなければ `bytes` を書く。
fn told(state: &mut State<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() != 0 {
        state.guest.write(out, bytes)?;
    }
    Ok(())
}

/// 頼みと違う答え。
const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("流れの頼みと違う答えが届いた"))
}

/// 置き場の NULL を断ってから、読み書きを頼む。
fn moving(state: &State<'_>, this: ComObject, buffer: Va, wanted: Wanted, next: Next) -> Stepped {
    flow_of(state.flows, this)?;
    if let Err(refusal) = given(buffer.get()) {
        return refused(refusal);
    }
    Ok(Step::Ask(wanted, next))
}

/// ISequentialStream::Read。
pub struct Read;

impl Operation for Read {
    type Args = (ComObject, Va, DataLength, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 置き場の NULL は 0 バイトでも E_INVALIDARG @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::read_bytes_are_written_with_their_count)
    fn start(state: State<'_>, (this, buffer, count, done): Self::Args) -> Stepped {
        moving(&state, this, buffer, Wanted::Pull { this: this.0, count: count.0 }, Next::Read { buffer, done })
    }

    /// # 契約
    /// - 拒む: 書けなければ access violation
    /// - 後: 読んだ中身を写し、読んだ数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::read_bytes_are_written_with_their_count)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Read { buffer, done }, Supplied::Pulled(bytes)) = (next, supplied) else { return Err(mismatched()) };
        let len = u32::try_from(bytes.len()).map_err(|_| Halt::Broken(Broken::State("流れから読んだ長さ")))?;
        if !bytes.is_empty() {
            state.guest.write(buffer, &bytes)?;
        }
        told(&mut state, done, &len.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// ISequentialStream::Write。
pub struct Write;

impl Operation for Write {
    type Args = (ComObject, Va, DataLength, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 中身の NULL は 0 バイトでも E_INVALIDARG @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::read_bytes_are_written_with_their_count)
    fn start(state: State<'_>, (this, buffer, count, done): Self::Args) -> Stepped {
        moving(&state, this, buffer, Wanted::Push { this: this.0, from: buffer, count: count.0 }, Next::Wrote { done })
    }

    /// # 契約
    /// - 拒む: 書けなければ access violation
    /// - 後: 書いた数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::read_bytes_are_written_with_their_count)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Wrote { done }, Supplied::Pushed(len)) = (next, supplied) else { return Err(mismatched()) };
        told(&mut state, done, &len.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// IStream::Seek。
pub struct Seek;

impl Operation for Seek {
    type Args = (ComObject, Offset, Offset, SeekOrigin, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 初期化の前は WINCODEC_ERR_NOTINITIALIZED、知らない起点は E_INVALIDARG @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::a_failed_seek_still_tells_the_outer_position)
    fn start(state: State<'_>, (this, low, high, origin, out): Self::Args) -> Stepped {
        if flow_of(state.flows, this)? == Flow::New {
            return refused(Refusal::NotInitialized);
        }
        let origin = match Origin::of(origin.0) {
            Ok(origin) => origin,
            Err(refusal) => return refused(refusal),
        };
        let by = Halves { low: low.0, high: high.0 }.whole().cast_signed();
        Ok(Step::Ask(Wanted::Go { this: this.0, origin, by }, Next::Sought { this: this.0, out }))
    }

    /// # 契約
    /// - 拒む: 書けなければ access violation
    /// - 後: 動いた後の位置を (出力先が NULL でなければ) 64 ビットで書いて S_OK。動けなければその答えで、ole32 の流れの上なら今の位置も書く @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::a_failed_seek_still_tells_the_outer_position)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Sought { out, .. }, Supplied::Went(Ok(at))) => {
                told(&mut state, out, &at.to_le_bytes())?;
                Ok(Step::Done(Answer::new(0)))
            }
            (Next::Sought { this, out }, Supplied::Went(Err(code))) => Ok(Step::Ask(Wanted::Outer { this }, Next::Stuck { out, code })),
            (Next::Stuck { out, code }, Supplied::Outer(at)) => {
                if let Some(at) = at {
                    told(&mut state, out, &at.to_le_bytes())?;
                }
                Ok(Step::Done(Answer::new(code)))
            }
            _ => Err(mismatched()),
        }
    }
}

/// IStream::Stat。
pub struct Stat;

impl Operation for Stat {
    type Args = (ComObject, Va, Flags);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: IWICStream でない物は `NotWicObject` で止まる
    /// - 後: 出力先の NULL は E_INVALIDARG @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::a_stat_gives_the_size)
    fn start(state: State<'_>, (this, out, _flags): Self::Args) -> Stepped {
        moving(&state, this, out, Wanted::Extent { this: this.0 }, Next::Stat { out })
    }

    /// # 契約
    /// - 拒む: 書けなければ access violation
    /// - 後: 種類と大きさと、ファイルの上の流れなら時刻の他が 0 の STATSTG を書いて S_OK @test(sake::guests wicsttime::the_default_host_matches_windows) @test(sake_windowscodecs_core::stream::io::tests::a_stat_gives_the_size) @kani(ole_stream_status)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        let (Next::Stat { out }, Supplied::Extent(size, times)) = (next, supplied) else { return Err(mismatched()) };
        let size = u32::try_from(size).map_err(|_| Halt::Broken(Broken::State("流れの大きさ")))?;
        let status = sake_ole32_core::stat::status(size);
        state.guest.write(out, &match times {
            Some(times) => stamped(status, times),
            None => status,
        })?;
        Ok(Step::Done(Answer::new(0)))
    }
}
