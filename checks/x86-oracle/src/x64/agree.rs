//! 命令の列を作る関数ごとに、相手と比べる。

use super::*;

/// 命令のバイト列を作る関数。
pub(super) type Source = fn(&mut Rng) -> [u8; 15];

/// 種ごとに別のスレッドと別の相手で比べ、食い違いが無いことを確かめる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, bytes);
}

/// 遠い分岐、呼び出し、復帰、IRET だけを、[`agree`] と同じように比べる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree_far<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, far::bytes);
}

/// ビットを扱う命令だけを、[`agree`] と同じように比べる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree_bits<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, bits::bytes);
}

/// SSE4.2 の文字列の比較だけを、[`agree`] と同じように比べる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree_strings<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, strings::bytes);
}

/// VEX の SIMD の命令だけを、[`agree`] と同じように比べる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree_avx<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, avx::bytes);
}

fn agree_on<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer, source: Source) {
    let workers: Vec<_> = (0..4)
        .map(|seed| {
            let machine = machine.clone();
            std::thread::spawn(move || compare(machine(), peer, 0x6436_0000 + seed, CASES, source))
        })
        .collect();
    let mut found = BTreeMap::new();
    for worker in workers {
        let (compared, more) = worker.join().unwrap();
        assert_eq!(compared, CASES);
        found.extend(more);
    }
    let shown: Vec<String> = found.iter().map(|(kind, message)| format!("{kind}\n  {message}")).collect();
    assert!(found.is_empty(), "{} 通りの食い違い ({peer:?}):\n{}", found.len(), shown.join("\n"));
}

