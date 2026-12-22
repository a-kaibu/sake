//! 標準入力の口。

pub use kome::Duration as Span;
use sake::host::StorageError;

/// 標準入力の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// まだ読んでいないバイトが届いている。
    Bytes,
    /// 全て読み、入力も終わっている。
    Ended,
    /// 届いておらず、まだ続きうる。
    Nothing,
}

/// 標準入力: 届いた順のバイトの列。端末やパイプと同じく、届いた分だけを先に読める。
pub trait Input {
    /// 届いていて、まだ読んでいないバイト。一つも届いていなければ、届くか終わるまで待つ。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければその理由
    /// - 後: まだ読んでいないバイトの先頭からの並び。入力が終わっていれば空 @test(reading_consumes_the_input_in_order)
    /// - 変える: self
    /// - 失敗: 変えうる self — ホストの読み込みが途中で止まる @test(a_failing_input_stops_the_run)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError>;

    /// バイトが届くか入力が終わるか、`limit` が過ぎるまで待つ。`limit` が無ければ限りなく待つ。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければその理由
    /// - 後: 待ち終えたときの様子。`limit` が無ければ `Nothing` ではない @test(polling_waits_for_the_input)
    /// - 変える: self
    /// - 失敗: 変えうる self — ホストの読み込みが途中で止まる
    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError>;

    /// 届いたバイトの先頭の `count` バイトを読み終えた。
    ///
    /// # 契約
    /// - 前: `count` は直前の [`Input::arrived`] の長さ以下 @caller
    /// - 後: 次の [`Input::arrived`] は、その後から始まる @test(reading_consumes_the_input_in_order)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さの上限は届いた分で決まり、型の上では見えない
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn consume(&mut self, count: usize);
}

/// 初めに全て届いている入力 (まだ読んでいない残り)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole<'a>(pub &'a [u8]);

impl Input for Whole<'_> {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        Ok(self.0)
    }

    fn wait(&mut self, _limit: Option<Span>) -> Result<Arrival, StorageError> {
        Ok(if self.0.is_empty() { Arrival::Ended } else { Arrival::Bytes })
    }

    ///
    /// 篩型で絞らない: 長さの上限は届いた分で決まり、型の上では見えない
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn consume(&mut self, count: usize) {
        self.0 = self.0.get(count..).unwrap_or(&[]);
    }
}
