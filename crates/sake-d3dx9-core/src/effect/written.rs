//! 引数の今の値の語、書いた語の覚え、パラメーターブロックの記録。値を変える方法はここだけで、記録中はどれも値を変えずに
//! 呼び出しを覚える (guest/d3dxfxapply.golden、guest/d3dxfxblock.golden)。

use core::ops::Range;

use sake_save::Save;

/// 値の語の一つの書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Patch {
    /// 値の語の場所。
    pub word: u32,
    /// 書き換えるビット。
    pub mask: u32,
    /// 書くビット。
    pub bits: u32,
    /// 書いた後の語を 0 か 1 にする。
    pub boolean: bool,
}

impl Patch {
    /// 語の全てを書き換える形 (場所と中身は呼ぶ側が名前で入れる)。
    pub const WHOLE: Self = Self { word: 0, mask: u32::MAX, bits: 0, boolean: false };

    const fn applied(self, held: u32) -> u32 {
        let merged = held & !self.mask | self.bits & self.mask;
        if self.boolean && merged != 0 { 1 } else { merged }
    }
}

/// テクスチャの値の語に置くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Texture {
    /// 値の語の場所。
    pub at: u32,
    /// テクスチャ (0 は NULL)。
    pub object: u32,
}

/// 記録した呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Record {
    /// 数の引数の語。
    Words {
        /// 引数の値の語の始まり。
        start: u32,
        /// 引数の値の語の終わり。
        end: u32,
        /// 書き換え。
        patches: Vec<Patch>,
    },
    /// SetTexture。記録の間テクスチャの参照を持つ。
    Texture(Texture),
    /// SetString。
    Text {
        /// 値の語の場所。
        at: u32,
        /// NUL を除く中身。
        text: Vec<u8>,
    },
    /// 数の引数への SetRawValue の呼び出し。
    Raw {
        /// 引数の番号。
        index: u32,
        /// 呼び出しの位置。
        offset: u32,
        /// 呼び出しの長さ。
        bytes: u32,
        /// 写した中身 (引数の大きさまで)。
        data: Vec<u8>,
    },
    /// オブジェクトの引数への SetRawValue。
    Overwritten(u32),
    /// 別の効果の引数への呼び出し。記録は呼んだ効果が持ち、適用は持ち主を書く。
    Foreign {
        /// 持ち主の効果。
        on: u32,
        /// 持ち主への呼び出し。
        record: Box<Record>,
    },
}

impl Record {
    /// この記録が参照を持つテクスチャ。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    #[must_use]
    pub fn held(&self) -> Option<u32> {
        match *self {
            Self::Foreign { ref record, .. } => record.held(),
            Self::Texture(Texture { object, .. }) if object != 0 => Some(object),
            Self::Texture(_) | Self::Words { .. } | Self::Text { .. } | Self::Raw { .. } | Self::Overwritten(_) => None,
        }
    }
}

/// SetTexture で値がどうなったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    /// 記録した (NULL でなければ参照を増やす)。
    Recorded,
    /// 同じテクスチャなので何もしない。
    Same,
    /// 入れ替えて、前のもの (0 は NULL) を返した。
    Swapped(u32),
}

/// 別の効果から書く間、しまっておく記録の状態。
#[derive(Debug, Save)]
pub struct Loan {
    recording: bool,
    records: Vec<Record>,
}

/// 値の語。
#[derive(Debug, Default, Save)]
pub struct Values {
    words: Vec<u32>,
    /// 送り直していない、書いた語の場所 ([始まり, 終わり]、最初に書いた順)。
    written: Vec<[usize; 2]>,
    /// BeginParameterBlock からの呼び出し。Begin でやめた記録は、次の BeginParameterBlock まで残る。
    records: Vec<Record>,
    recording: bool,
}

impl Values {
    /// 初めの値。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub const fn new(words: Vec<u32>) -> Self {
        Self { words, written: Vec::new(), records: Vec::new(), recording: false }
    }

    /// 全ての語。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub fn all(&self) -> &[u32] {
        &self.words
    }

    /// `at` の語。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub fn get(&self, at: Range<usize>) -> Option<&[u32]> {
        self.words.get(at)
    }

    /// 引数の値の語 `at` を `patches` で書き換える。値が変わらなくても、書いた語として覚える。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn store(&mut self, at: Range<usize>, patches: Vec<Patch>) -> Option<()> {
        self.words.get(at.clone())?;
        if patches.iter().any(|patch| !at.contains(&sake_num::host_len(patch.word))) {
            return None;
        }
        if self.recording {
            let (start, end) = (sake_num::len32(at.start)?, sake_num::len32(at.end)?);
            self.records.push(Record::Words { start, end, patches });
            return Some(());
        }
        for patch in patches {
            let word = self.words.get_mut(sake_num::host_len(patch.word))?;
            *word = patch.applied(*word);
        }
        let range = [at.start, at.end];
        if !self.written.contains(&range) {
            self.written.push(range);
        }
        Some(())
    }

    /// テクスチャの値の語 `at` に `object` を置く。同じものは書いたことにしない (CommitChanges は送り直さない)。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub fn place(&mut self, texture: Texture) -> Option<Placed> {
        if self.recording {
            self.records.push(Record::Texture(texture));
            return Some(Placed::Recorded);
        }
        let Texture { at, object } = texture;
        let start = sake_num::host_len(at);
        let held = *self.words.get(start)?;
        if held == object {
            return Some(Placed::Same);
        }
        self.store(start..start.checked_add(1)?, vec![Patch { word: at, bits: object, ..Patch::WHOLE }])?;
        Some(Placed::Swapped(held))
    }

    /// 記録中なら SetString を覚える。そうでなければ、写しを置く中身を返す。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub fn text(&mut self, at: u32, text: Vec<u8>) -> Option<Vec<u8>> {
        if !self.recording {
            return Some(text);
        }
        self.records.push(Record::Text { at, text });
        None
    }

    /// 記録中なら SetRawValue の呼び出し `call` を覚える。そうでなければ返す。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub fn call(&mut self, call: Record) -> Option<Record> {
        if !self.recording {
            return Some(call);
        }
        self.records.push(call);
        None
    }

    /// 別の効果から書く間、記録するかを呼んだ効果の `recording` にする。
    ///
    /// @test(effect::written::tests::a_loan_keeps_what_the_caller_would_record)
    #[must_use]
    pub fn lend(&mut self, recording: bool) -> Loan {
        Loan { recording: core::mem::replace(&mut self.recording, recording), records: core::mem::take(&mut self.records) }
    }

    /// [`Self::lend`] の前に戻し、その間に記録した呼び出しを返す。
    ///
    /// @test(effect::written::tests::a_loan_keeps_what_the_caller_would_record)
    pub fn give_back(&mut self, Loan { recording, records }: Loan) -> Vec<Record> {
        self.recording = recording;
        core::mem::replace(&mut self.records, records)
    }

    /// 記録中か。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    #[must_use]
    pub const fn recording(&self) -> bool {
        self.recording
    }

    /// 記録を始める。やめた記録が残っていれば返す。記録中なら `None`。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub fn record(&mut self) -> Option<Vec<Record>> {
        if self.recording {
            return None;
        }
        self.recording = true;
        Some(core::mem::take(&mut self.records))
    }

    /// 記録を終えて中身を返す。記録中でなければ `None`。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub fn finish(&mut self) -> Option<Vec<Record>> {
        if !core::mem::replace(&mut self.recording, false) {
            return None;
        }
        Some(core::mem::take(&mut self.records))
    }

    /// 記録をやめる (ID3DXEffect::Begin)。覚えた呼び出しは残る。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    pub const fn abandon(&mut self) {
        self.recording = false;
    }

    /// 終えていない、かやめた記録の呼び出し。
    ///
    /// @test(effect::written::tests::nothing_changes_while_recording)
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// 書いた語の場所 (最初に書いた順)。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn written(&self) -> impl Iterator<Item = Range<usize>> {
        self.written.iter().map(|&[start, end]| start..end)
    }

    /// 全て送り直した。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn settle(&mut self) {
        self.written = Vec::new();
    }
}

#[cfg(test)]
mod tests;
