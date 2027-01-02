//! ケイパビリティ (`capget`・`capset`) の欄の形と判断。
//!
//! sake のプロセスは、権限を全て持つか、一つも持たないかのどちらか。

/// 一番大きい権限の番号 (CAP_CHECKPOINT_RESTORE)。
pub const LAST: u64 = 40;
/// 番号が [`LAST`] までの権限を全て立てた集まり。
pub const EVERY: u64 = (1 << (LAST + 1)) - 1;

/// プロセスの持つ権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    /// 権限の全て。
    Every,
    /// 一つも無い。
    Nothing,
}

/// 権限の判断に要る、プロセスの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bearer {
    /// 利用者の名前空間の権限を持つか。
    pub capable: bool,
    /// 利用者の番号。
    pub user: u32,
    /// 始めのものでない名前空間に居るか。
    pub named: bool,
}

/// プロセスが持つ権限。名前空間の権限を持つか、始めの名前空間の利用者 0 なら全て。
///
/// # 契約
/// - 後: `capable` か、`user` が 0 で `named` でなければ全て @test(tests::only_the_privileged_hold_anything)
#[must_use]
pub const fn holding(Bearer { capable, user, named }: Bearer) -> Holding {
    if capable || user == 0 && !named { Holding::Every } else { Holding::Nothing }
}

/// 権限の三つの集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sets {
    /// 今使える権限。
    pub effective: u64,
    /// 使えるようにできる権限。
    pub permitted: u64,
    /// 実行するファイルの入れ替えで渡す権限。
    pub inheritable: u64,
}

impl Holding {
    /// この持ち方の集まり。
    #[must_use]
    pub const fn sets(self) -> Sets {
        match self {
            Holding::Every => Sets { effective: EVERY, permitted: EVERY, inheritable: 0 },
            Holding::Nothing => Sets { effective: 0, permitted: 0, inheritable: 0 },
        }
    }
}

/// 権限を読むか替えるか (`capget`・`capset`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// `capget`。
    Get,
    /// `capset`。
    Set,
}

/// `struct __user_cap_header_struct` の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// 32 ビットの組一つ (`_LINUX_CAPABILITY_VERSION_1`)。
    One,
    /// 組二つ (`_LINUX_CAPABILITY_VERSION_2`・`_3`)。
    Two,
}

/// 知らない版を頼まれたときに、代わりに書く版 (`_LINUX_CAPABILITY_VERSION_3`)。
pub const PREFERRED: u32 = 0x2008_0522;

impl Version {
    /// 頼まれた版の番号の表す版。知らない番号は `None`。
    #[must_use]
    pub const fn of(number: u32) -> Option<Version> {
        match number {
            0x1998_0330 => Some(Version::One),
            0x2007_1026 | PREFERRED => Some(Version::Two),
            _ => None,
        }
    }

    /// `struct __user_cap_data_struct` (三つの 32 ビット) の並びの数。
    #[must_use]
    pub const fn structures(self) -> usize {
        match self {
            Version::One => 1,
            Version::Two => 2,
        }
    }

    /// 並び全てのバイト数。
    #[must_use]
    pub const fn length(self) -> usize {
        match self {
            Version::One => 12,
            Version::Two => 24,
        }
    }
}

/// `capget` が書く並び。組ごとに、実効・許し・引き継ぎの下の 32 ビット、次の組は上の 32 ビット。
///
/// # 契約
/// - 後: [`requested`] で読むと、版に収まる所は元の集まり @test(tests::the_written_sets_read_back)
#[must_use]
pub fn reported(sets: Sets, version: Version) -> Vec<u8> {
    let mut out = Vec::with_capacity(version.length());
    for structure in 0..version.structures() {
        for set in [sets.effective, sets.permitted, sets.inheritable] {
            let [a, b, c, d, e, f, g, h] = set.to_le_bytes();
            let half = if structure == 0 { [a, b, c, d] } else { [e, f, g, h] };
            out.extend_from_slice(&half);
        }
    }
    out
}

/// `capset` に渡した並びの指す集まり。版の無い所は 0 で、知らない番号の権限は黙って落とす。
///
/// # 契約
/// - 後: 番号が [`LAST`] までの権限だけ @test(tests::the_written_sets_read_back)
#[must_use]
pub fn requested(bytes: &[u8]) -> Sets {
    let mut words = [0u32; 6];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    let [effective, permitted, inheritable, high_effective, high_permitted, high_inheritable] = words;
    let joined = |low: u32, high: u32| (u64::from(low) | u64::from(high) << 32) & EVERY;
    Sets { effective: joined(effective, high_effective), permitted: joined(permitted, high_permitted), inheritable: joined(inheritable, high_inheritable) }
}

/// `capset` の頼みの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 今の集まりのまま。
    Same,
    /// 今より広げるので EPERM。
    Forbidden,
    /// Linux は許すが、一部の権限だけを持つ形になる。
    Partial,
}

/// `held` を持つスレッドの `capset` が、`wanted` にできるか。
///
/// 実効は許しの中、許しは今の許しの中、引き継ぎは今の許しと引き継ぎの中でなければならない。
///
/// # 契約
/// - 後: 今と同じ集まりは `Same` @test(tests::nothing_can_only_be_kept)
#[must_use]
pub const fn change(held: Holding, wanted: Sets) -> Change {
    let now = held.sets();
    let widening = wanted.effective & !wanted.permitted != 0 || wanted.permitted & !now.permitted != 0 || wanted.inheritable & !(now.permitted | now.inheritable) != 0;
    if widening {
        Change::Forbidden
    } else if wanted.effective == now.effective && wanted.permitted == now.permitted && wanted.inheritable == now.inheritable {
        Change::Same
    } else {
        Change::Partial
    }
}

#[cfg(test)]
mod tests;
