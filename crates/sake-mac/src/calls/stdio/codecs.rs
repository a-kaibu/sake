//! libz と libiconv の呼び出し: 状態と、呼び出しの振り分け。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_mac_core::stdio::Codec;
use sake_mac_core::zlib;
use sake_guestmem::region::Region;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_x64::{Cpu, Reg};
use sake_zlib::Inflater;

use super::{Service, Stop};
use crate::calls::Input;
use crate::end::Case;

mod convert;
mod inflate;

/// 一つのプロセスの libz と libiconv の状態。
#[derive(Debug, Default)]
pub(super) struct Codecs {
    /// `z_stream` の番地ごとの流れ。
    inflating: BTreeMap<u64, Inflating>,
    /// これまでに作った流れの数 (`state` の欄に書く、流れの見分け)。
    made: u64,
    /// ゲストに置いた定数の文字列の番地。
    strings: BTreeMap<&'static [u8], u64>,
    /// `iconv_open` の返した、閉じていない変換。
    converters: BTreeSet<u64>,
}

/// 一つの流れ。
#[derive(Debug)]
struct Inflating {
    inflater: Inflater,
    /// 構造体の `state` の欄の値。
    token: u64,
}

impl Codecs {
    /// `fork` した子の状態。流れは写す (写せなければ子では使えない)。
    pub(super) fn forked(&self) -> Codecs {
        let inflating = self.inflating.iter().filter_map(|(at, one)| Some((*at, Inflating { inflater: one.inflater.copied()?, token: one.token }))).collect();
        Codecs { inflating, made: self.made, strings: self.strings.clone(), converters: self.converters.clone() }
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// libz と libiconv の関数。`arguments` は初めの四つの引数。
    pub(super) fn codec(&mut self, cpu: &Cpu, call: Codec, arguments: [u64; 4]) -> Result<u64, Stop> {
        let [first, second, third, fourth] = arguments;
        match call {
            Codec::ZlibVersion => self.constant(zlib::VERSION),
            Codec::Crc32 => self.checksum(first, second, third),
            Codec::InflateInit => self.inflate_started(first, second, third).map(returned),
            Codec::Inflate => self.inflated(first, second).map(returned),
            Codec::InflateEnd => self.inflate_ended(first).map(returned),
            Codec::DeflateInit | Codec::Deflate | Codec::DeflateEnd => Err(Stop::Unmeasured(Case::Compression)),
            Codec::IconvOpen => self.converter_opened(first, second),
            Codec::Iconv => self.converted_text([first, second, third, fourth, cpu.reg(Reg::R8)]),
            Codec::IconvClose => self.converter_closed(first),
        }
    }

    /// `text` (0 で終わる) を置いた番地。同じ文字列は一度だけ置く。
    fn constant(&mut self, text: &'static [u8]) -> Result<u64, Stop> {
        if let Some(at) = self.libc.codecs.strings.get(text) {
            return Ok(*at);
        }
        let at = self.allocate(sake_mem::guest::len64(text.len()))?;
        self.store(at, text)?;
        self.libc.codecs.strings.insert(text, at);
        Ok(at)
    }
}

/// `int` の戻り値の RAX。
fn returned(code: i32) -> u64 {
    u64::from(code.cast_unsigned())
}
