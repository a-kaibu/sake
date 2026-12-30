//! 書式の引数を、引数一つの幅ごとに読む。

use sake_user32_core::longs::Halves;
use sake::run::CodePage;
use kome::ProcessId;
use sake::win::Env;
use sake::win::api::At;
use sake::guest::Va;
use sake::win::word::Word;
use sake::win::Reply;
use sake::end::End;
use sake::win::state;
use sake::win::api::unsupported;
use sake::win::abi;
use sake::win::abi::Guest;
use crate::cases::User32Case;
use crate::Encoding;
use sake_user32_core::printf::Kind;
use sake_user32_core::printf::Size;
use sake_user32_core::printf::Spec;
use sake::win::kernel32::codepage::widen;
use sake::win::kernel32::codepage::ansi;
use sake::win::kernel32::codepage::cp932::Invalid;
use sake::win::kernel32::codepage::cp932::is_lead;
use super::Page;
use super::Stop;
use super::integer;
use super::source;
use super::character;
use super::signed;

/// 呼び出し元のスタックに積まれた引数を順に読むもの。
pub(super) struct Stack<'c, 'e> {
    /// 呼んだ関数の名前。
    pub(super) api: &'static str,
    /// 書式と出力の文字種。
    pub(super) encoding: Encoding,
    /// 文字種を変えるときの ANSI のコードページ。
    pub(super) code_page: CodePage,
    /// 呼び出したプロセス。
    pub(super) process: ProcessId,
    /// ゲストのメモリ。
    pub(super) env: &'c mut Env<'e>,
    /// 次の引数の番地。
    pub(super) slot: Va,
    /// 引数一つの幅 (32 ビットは 4 バイト、x64 は 8 バイト)。
    pub(super) width: Word,
    /// 呼び出した位置 (アクセス違反の例外を上げる位置)。
    pub(super) at: At,
}

impl Stack<'_, '_> {
    /// 次の引数を、引数一つの幅で読む。
    #[flux_rs::sig(fn(&mut Self) -> Result<Result<u64, Reply>, End>)]
    pub(super) fn word(&mut self) -> Result<Result<u64, Reply>, End> {
        let (word, next) = match self.width {
            Word::Narrow => (abi::read_value::<u32>(self.process, self.env, self.slot).or_raise(self.at)?.map(u64::from), self.slot.wrapping_add(4)),
            Word::Wide => (abi::read_value::<u64>(self.process, self.env, self.slot).or_raise(self.at)?, self.slot.wrapping_add(8)),
        };
        self.slot = next;
        Ok(word)
    }

    /// `%I64d` などの 64 ビットの整数の引数。32 ビットでは二語で、下の語が先。
    pub(super) fn quad(&mut self, first: u64) -> Result<Result<u64, Reply>, End> {
        match self.width {
            Word::Narrow => Ok(self.word()?.map(|high| {
                let ([a, b, c, d, ..], [e, f, g, h, ..]) = (first.to_le_bytes(), high.to_le_bytes());
                Halves { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }.whole()
            })),
            Word::Wide => Ok(Ok(first)),
        }
    }

    /// `pointer` の 0 で終わる、文字種 `source` の文字列を、文字の単位の並びで読む (精度が短くても終わりの 0 まで読む)。
    ///
    /// # 契約
    /// - 拒む: 止める失敗は `End`
    /// - 後: 読めれば文字列、終わりの 0 までのどこかが読めなければアクセス違反の例外の答え @test(sake::guests printfset::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むときの写しの状態だけ
    #[flux_rs::sig(fn(&mut Self, Encoding, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
    pub(super) fn text(&mut self, source: Encoding, pointer: Va) -> Result<Result<Vec<u16>, Reply>, End> {
        let read = match source {
            Encoding::Ansi => abi::read_c_string(self.process, self.env, pointer, usize::MAX)
                .or_raise(self.at)?
                .map(|text| text.map(|bytes| bytes.into_iter().map(u16::from).collect())),
            Encoding::Wide => abi::read_wide(self.process, self.env, pointer, usize::MAX).or_raise(self.at)?.map(|text| text.map(|text| text.units().to_vec())),
        };
        match read {
            Ok(Some(text)) => Ok(Ok(text)),
            Ok(None) => Err(state("終わりの無い文字列")),
            Err(reply) => Ok(Err(reply)),
        }
    }

    /// 文字種 `source` の並び `units` を、出力の文字種の並びにする。`single` は `%c` の一単位。
    ///
    /// # 契約
    /// - 拒む: 1252 の表に無い文字をバイトにするか、932 で変換できない列のある文字列を UTF-16 にするなら `Unsupported`
    /// - 後: 同じ文字種ならそのまま、違えば ANSI のコードページで変えた並び。932 の先行バイト一つだけの `%c` は 0 @test(sake::guests printfset::the_default_host_matches_windows) @test(sake::guests japan::printfset::the_japanese_host_matches_windows)
    pub(super) fn converted(&self, source: Encoding, units: Vec<u16>, single: bool) -> Result<Vec<u16>, End> {
        match (source, self.encoding) {
            (Encoding::Ansi, Encoding::Ansi) | (Encoding::Wide, Encoding::Wide) => Ok(units),
            (Encoding::Wide, Encoding::Ansi) => {
                let bytes = ansi(&units, self.code_page).ok_or(unsupported(self.api, User32Case::PrintfUnmeasuredFormat))?;
                Ok(bytes.into_iter().map(u16::from).collect())
            }
            (Encoding::Ansi, Encoding::Wide) => {
                let bytes: Vec<u8> = units.iter().map(|unit| unit.to_le_bytes()).map(|[low, _]| low).collect();
                if single && self.code_page == CodePage::Japanese && bytes.first().is_some_and(|byte| is_lead(*byte)) {
                    return Ok(vec![0]);
                }
                let invalid = if single { Invalid::Replace } else { Invalid::Fail };
                widen(&bytes, self.code_page, invalid).ok_or(unsupported(self.api, User32Case::PrintfUnmeasuredFormat))
            }
        }
    }

    /// 書式 `kind`・`spec` の引数を読んで、`page` へ書く。
    ///
    /// # 契約
    /// - 拒む: [`integer`] と [`Stack::converted`] の拒むもの、精度が二バイトの `%c` を切る組は `Unsupported`
    /// - 後: 引数を書いたか、上限に当たった `Stop`。引数か文字列が読めなければアクセス違反の例外の答え @test(sake::guests printfend::the_default_host_matches_windows) @test(sake::guests printfset::the_default_host_matches_windows)
    #[flux_rs::sig(fn(&mut Self, &mut Page, Kind, Spec) -> Result<Result<Result<(), Stop>, Reply>, End>)]
    pub(super) fn convert(&mut self, page: &mut Page, kind: Kind, spec: Spec) -> Result<Result<Result<(), Stop>, Reply>, End> {
        let value = match self.word()? {
            Ok(value) => value,
            Err(reply) => return Ok(Err(reply)),
        };
        let [first, second, third, fourth, ..] = value.to_le_bytes();
        let low = u32::from_le_bytes([first, second, third, fourth]);
        // `I` は番地の幅の整数。
        let size = match (spec.size, self.width) {
            (Size::Pointer, Word::Wide) => Size::Quad,
            (size, Word::Narrow | Word::Wide) => size,
        };
        let spec = Spec { size, ..spec };
        let (other, single) = match kind {
            Kind::Signed | Kind::Unsigned | Kind::Lower | Kind::Upper if spec.size == Size::Quad => {
                let value = match self.quad(value)? {
                    Ok(value) => value,
                    Err(reply) => return Ok(Err(reply)),
                };
                let long = value.cast_signed();
                let number = if kind == Kind::Signed { (long < 0, long.unsigned_abs()) } else { (false, value) };
                return integer(self.api, self.width, page, kind, spec, number).map(Ok);
            }
            Kind::Signed => {
                let value = signed(self.encoding, spec.size, low);
                return integer(self.api, self.width, page, kind, spec, (value < 0, u64::from(value.unsigned_abs()))).map(Ok);
            }
            Kind::Unsigned | Kind::Lower | Kind::Upper => return integer(self.api, self.width, page, kind, spec, (false, u64::from(low))).map(Ok),
            Kind::Pointer => return integer(self.api, self.width, page, kind, spec, (false, value)).map(Ok),
            Kind::Text => (false, false),
            Kind::OtherText => (true, false),
            Kind::Character => (false, true),
            Kind::OtherCharacter => (true, true),
        };
        let source = source(self.encoding, spec.size, other);
        let units = if single {
            vec![character(source, low)]
        } else if value == 0 {
            Vec::new()
        } else {
            let pointer = u32::try_from(value).map_err(|_| state("4 GiB より上の文字列の番地"))?;
            match self.text(source, Va::new(pointer))? {
                Ok(units) => units,
                Err(reply) => return Ok(Err(reply)),
            }
        };
        let mut units = self.converted(source, units, single)?;
        // 負の精度は無いのと同じ。
        if let Ok(precision) = usize::try_from(spec.precision) {
            if single && precision != 0 && precision < units.len() {
                return Err(unsupported(self.api, User32Case::PrintfUnmeasuredFormat));
            }
            units.truncate(precision);
        }
        page.text(spec, &units, source != self.encoding).map(Ok)
    }
}
