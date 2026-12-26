//! ファイルの中の範囲 (LockFile の錠と、読み書きする所)。

use sake_geom::Span as Bytes;
use sake_save::Save;

/// ファイルの中の範囲。長さは 0 でもよく、終わりは 2 の 64 乗まで。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = |span: &Span| Span::new(Bytes { start: span.start, len: span.len }).is_some())]
pub struct Span {
    #[save(1)]
    start: u64,
    #[save(2)]
    len: u64,
}

impl Span {
    /// 始まり `start` と長さ `len` の範囲。
    ///
    /// # 契約
    /// - 拒む: 最後のバイトの位置が 64 ビットをあふれれば `None`
    /// - 後: その範囲 @kani(file_span_collisions) @test(sake::guests filelock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と長さはどの値でも (あふれは戻り値で答える)
    #[must_use]
    pub const fn new(Bytes { start, len }: Bytes<u64>) -> Option<Self> {
        if len > 0 && start.checked_add(len.saturating_sub(1)).is_none() { None } else { Some(Self { start, len }) }
    }

    /// 位置 `start` から `len` バイトの読み書きする範囲 (64 ビットの終わりで切る)。
    ///
    /// # 契約
    /// - 後: `start` から `len` バイト。2 の 64 乗を越える所は含めない @kani(file_span_collisions)
    ///
    /// 篩型で絞らない: 位置と長さはどの値でも (あふれは切る)
    #[must_use]
    pub const fn within(Bytes { start, len }: Bytes<u64>) -> Self {
        let room = u64::MAX.saturating_sub(start);
        Self { start, len: if len > room { room.saturating_add(1) } else { len } }
    }

    /// 二つの範囲がぶつかるか。長さ 0 の範囲は、位置が他の範囲の内側 (始まりと終わりを除く) にあるときだけぶつかる
    /// (guest/filelock.golden の zero・edge・inner・origin)。
    ///
    /// # 契約
    /// - 後: 互いの始まりが相手の終わりより前か @kani(file_span_collisions) @test(sake::guests filelock::the_default_host_matches_windows)
    #[must_use]
    pub const fn collides(self, other: Self) -> bool {
        before_end(self.start, other) && before_end(other.start, self)
    }
}

/// 位置 `at` が `span` の終わりより前か (終わりは 2 の 64 乗でありうるので、始まりからの距離で比べる)。
///
/// # 契約
/// - 後: `at` が `span` の始まりより前か、始まりからの距離が長さより小さいか @kani(file_span_collisions)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
const fn before_end(at: u64, span: Span) -> bool {
    match at.checked_sub(span.start) {
        Some(distance) => distance < span.len,
        None => true,
    }
}

#[cfg(kani)]
mod proofs;
