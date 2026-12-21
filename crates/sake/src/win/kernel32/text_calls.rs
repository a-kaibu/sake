//! 文字列を一つずつ呼び戻しへ渡す列挙 (kernel32 の `EnumCalendarInfoA`・`EnumSystemLocalesA`・`EnumSystemLocalesEx`)。
//! 呼び戻しが 0 を返すか文字列が尽きれば列挙は TRUE を返す。

use crate::win::Reply;
use crate::win::api::TRUE;
use crate::win::callback::{Arg, Callback, Then};

/// 文字列だけを渡す呼び出しの引数 (文字列は終わりの 0 を含むバイト)。
///
/// # 契約
/// - 後: 文字列ごとに、その中身をスタックに置く一つの引数
///
/// 篩型で絞らない: 文字列はどの長さでも (包むだけ)
#[flux_rs::sig(fn(Vec<Vec<u8>>) -> Vec<Vec<Arg>>)]
pub(in crate::win) fn texts_only(texts: Vec<Vec<u8>>) -> Vec<Vec<Arg>> {
    texts.into_iter().map(|text| vec![Arg::Block(text)]).collect()
}

/// 残りの呼び出し `rest` の最初を呼び戻し `proc` へ渡す答え。
///
/// # 契約
/// - 拒む: 残りが無ければ `None`
/// - 後: 最初の呼び出しの引数で呼び、続きは残り @test(sake::guests calinfo::the_default_host_matches_windows) @test(sake::guests locales::the_default_host_matches_windows)
///
/// 篩型で絞らない: 呼び戻しのアドレスはどの値でも (渡すだけ)
#[flux_rs::spec(fn(u32, Vec<Vec<Arg>>) -> Option<Reply>)]
pub(in crate::win) fn next_call(proc: u32, mut rest: Vec<Vec<Arg>>) -> Option<Reply> {
    if rest.is_empty() {
        return None;
    }
    let args = rest.remove(0);
    Some(Reply::Call(Callback { target: proc, args, then: Then::Texts { target: proc, rest } }))
}

/// 呼び戻しが `result` を返した後。0 なら止め、さもなければ次の文字列。
///
/// # 契約
/// - 拒む: なし
/// - 後: 0 か残りが無ければ TRUE、さもなければ次の文字列で呼ぶ @test(sake::guests calinfo::the_default_host_matches_windows) @test(sake::guests locales::the_default_host_matches_windows)
///
/// 篩型で絞らない: 呼び戻しの値はどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(u32, Vec<Vec<Arg>>, u32) -> Reply)]
pub(in crate::win) fn returned(target: u32, rest: Vec<Vec<Arg>>, result: u32) -> Reply {
    if result == 0 {
        return Reply::Return(TRUE);
    }
    next_call(target, rest).unwrap_or(Reply::Return(TRUE))
}
