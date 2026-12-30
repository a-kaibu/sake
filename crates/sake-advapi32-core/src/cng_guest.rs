//! bcrypt と ncrypt が、ゲストの鍵の引数を読み、答えを書くもの。読めない・書けない・長すぎる使い方は、呼んだ関数の理由 `case` で断る。

use sake_cng_core::{Hash, InfoForm, Output, Padding, Pointers};
use sake_core::end::Case;
use sake_num::host_len;
use sake_winapi::args::Capacity;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PaddingAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::random::Stream;

#[cfg(test)]
mod tests;

/// 読むバイト列の上限 (これより長いものは測っていない)。
const BYTES_LIMIT: usize = 1 << 16;
/// 読む名前の単位の上限 (これより長い名前は測っていない)。
const NAME_LIMIT: usize = 256;
/// 鍵の名前として読む長さの上限。
const KEY_NAME_LIMIT: usize = 4096;

/// ゲストの引数を読み書きする口と、断るときの理由。
pub struct Cng<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 扱わない使い方の理由。
    pub case: Case,
}

impl<'a> Cng<'a> {
    /// `guest` を理由 `case` で読む口。
    #[must_use]
    pub const fn new(guest: Guest<'a>, case: Case) -> Self {
        Cng { guest, case }
    }

    /// 扱わない使い方での終わり。
    #[must_use]
    pub const fn refused(&self) -> Halt {
        Halt::Refused(self.case)
    }

    /// 触れられない番地を、この呼び出しの扱わない使い方にする。
    fn faultless<T>(&self, done: Result<T, Halt>) -> Result<T, Halt> {
        match done {
            Err(Halt::Fault(_)) => Err(self.refused()),
            other => other,
        }
    }

    /// `at` から `len` バイトを読む。
    ///
    /// # 契約
    /// - 拒む: 読めないか長すぎれば `Refused`
    /// - 後: 読んだバイト列。長さ 0 なら番地を読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn bytes_at(&mut self, at: Va, len: Capacity) -> Result<Vec<u8>, Halt> {
        let len = host_len(len.0);
        if len == 0 {
            return Ok(Vec::new());
        }
        if len > BYTES_LIMIT {
            return Err(self.refused());
        }
        let read = self.guest.read_vec(at, len);
        self.faultless(read)
    }

    /// `at` の語を読む。
    ///
    /// # Errors
    ///
    /// 読めなければ `Refused`。
    pub fn word_at(&mut self, at: Va) -> Result<u32, Halt> {
        let read = self.guest.read::<4>(at);
        self.faultless(read).map(u32::from_le_bytes)
    }

    /// `at` の番地の欄 (幅 `width`) を読む。
    ///
    /// # 契約
    /// - 拒む: 読めないか、4 GiB から先の番地は `Refused`
    /// - 後: 番地 @test(sake::guests x64ncrypt::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn pointer_at(&mut self, at: Va, width: Word) -> Result<Va, Halt> {
        match width {
            Word::Narrow => Ok(Va::new(self.word_at(at)?)),
            Word::Wide => {
                let read = self.guest.read::<8>(at);
                let pointer = self.faultless(read)?;
                u32::try_from(u64::from_le_bytes(pointer)).map(Va::new).map_err(|_| self.refused())
            }
        }
    }

    /// `at` へ書く。
    ///
    /// # Errors
    ///
    /// 書けなければ `Refused`。
    pub fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        let written = self.guest.write(at, bytes);
        self.faultless(written)
    }

    /// NULL なら `None`、他は名前の単位を読む。
    ///
    /// # 契約
    /// - 拒む: 読めないか 256 単位より長い名前は `Refused`
    /// - 後: 終わりの 0 を除く単位 @test(sake::guests bcryptrng::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn name_at(&mut self, at: Va) -> Result<Option<Vec<u16>>, Halt> {
        self.text_at(at, NAME_LIMIT)
    }

    /// NULL なら `None`、他は鍵の名前の単位を読む。Windows が受けるより長い名前も、長すぎると答えるために読む。
    ///
    /// # 契約
    /// - 拒む: 読めないか、[`KEY_NAME_LIMIT`] 以上の名前は `Refused`
    /// - 後: NULL は `None` @test(sake::guests ncryptname::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn key_name_at(&mut self, at: Va) -> Result<Option<Vec<u16>>, Halt> {
        self.text_at(at, KEY_NAME_LIMIT)
    }

    fn text_at(&mut self, at: Va, limit: usize) -> Result<Option<Vec<u16>>, Halt> {
        if at.get() == 0 {
            return Ok(None);
        }
        let read = self.guest.wide_string(at, limit);
        self.faultless(read)?.map(Some).ok_or_else(|| self.refused())
    }

    /// padding info `info` を、形 `form` で読む。
    ///
    /// # 契約
    /// - 拒む: 読めないもの、測っていないハッシュの名前、名前が NULL の PSS は `Refused`
    /// - 後: NULL なら無し。PKCS1 か PSS の形で読み、形を言わない旗では読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
    fn padding_at(&mut self, info: PaddingAt, form: InfoForm) -> Result<Padding, Halt> {
        let at = info.at();
        if at.get() == 0 {
            return Ok(Padding::None);
        }
        if form == InfoForm::Unread {
            return Ok(Padding::Unread);
        }
        let name = self.pointer_at(at, info.width())?;
        let hash = match self.name_at(name)? {
            Some(name) => Some(Hash::named(&name).ok_or_else(|| self.refused())?),
            None => None,
        };
        if form == InfoForm::Pkcs1 {
            return Ok(Padding::Pkcs1(hash));
        }
        let hash = hash.ok_or_else(|| self.refused())?;
        let salt = host_len(self.word_at(Va::new(pointers(info.width()).after_one(at.get())))?);
        Ok(Padding::Pss { hash, salt })
    }

    /// 署名と確かめの引数: 形 `form` で読んだ padding info と、ハッシュ。
    ///
    /// # Errors
    ///
    /// 読めなければ `Refused`。
    pub fn signed_input(&mut self, form: InfoForm, (padding, hash, length): (PaddingAt, Va, Capacity)) -> Result<(Padding, Vec<u8>), Halt> {
        let padding = self.padding_at(padding, form)?;
        Ok((padding, self.bytes_at(hash, length)?))
    }

    /// `output` を `result` と `out` へ書いて状態を返す。
    ///
    /// # Errors
    ///
    /// 書けないか、長さが 32 ビットを超えれば `Refused`。
    pub fn give(&mut self, output: Output, (out, result): (Va, Va)) -> Result<Answer, Halt> {
        if let Some(length) = output.length {
            let length = u32::try_from(length).map_err(|_| self.refused())?;
            self.write(result, &length.to_le_bytes())?;
        }
        if let Some(bytes) = output.bytes {
            self.write(out, &bytes)?;
        }
        Ok(Answer::new(output.status))
    }
}

/// bcrypt か ncrypt の関数が借りるゲストのメモリと状態 `S`。
pub struct Borrowed<'a, S> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// DLL の状態。
    pub state: &'a mut S,
}

impl<S> Borrowed<'_, S> {
    /// 理由 `case` で引数を読み書きする口と、状態。
    pub(crate) fn parts(&mut self, case: impl Into<Case>) -> (Cng<'_>, &mut S) {
        (Cng::new(self.guest.reborrow(), case.into()), self.state)
    }
}

/// 呼んだ幅の番地の欄。
#[must_use]
pub const fn pointers(width: Word) -> Pointers {
    match width {
        Word::Narrow => Pointers::Four,
        Word::Wide => Pointers::Eight,
    }
}

/// 出力先 `out` の大きさ。NULL なら `None`。
#[must_use]
pub fn room(out: Va, length: Capacity) -> Option<usize> {
    if out.get() == 0 { None } else { Some(host_len(length.0)) }
}

/// 並び `stream` の次の種を取り、使った数 `used` を進める。
pub fn seed(stream: Stream, used: &mut u64) -> [u8; 32] {
    let seed = stream.seed(*used);
    *used = seed.used;
    seed.bytes
}
