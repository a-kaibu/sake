//! 繰り返し一回ごとの確保の回数の契約。
//!
//! 数のゲートは変更前より増えた分しか見ないので、前からある確保は素通りする。この契約は一回ごとの回数そのものを
//! 書いておく: 増えれば退行、減れば書いた数を下げる (ラベル perf-increase では通らない)。0 でない数は、
//! 減らす余地が残っている場面である。

use super::{Check, Contract, Expect, Verdict, nudge, value};
use crate::synth::CALLS;

/// 繰り返しの組 (一回と二回)。
pub(super) const LOOPS: [(&str, &str); 23] = [
    ("apiloop.1x.optimizing", "apiloop.2x.optimizing"),
    ("peekloop.1x.optimizing", "peekloop.2x.optimizing"),
    ("gateloop.1x.optimizing", "gateloop.2x.optimizing"),
    ("sectionloop.1x.optimizing", "sectionloop.2x.optimizing"),
    ("allocloop.1x.optimizing", "allocloop.2x.optimizing"),
    ("writeloop.1x.optimizing", "writeloop.2x.optimizing"),
    ("rewriteloop.1x.optimizing", "rewriteloop.2x.optimizing"),
    ("convertloop.1x.optimizing", "convertloop.2x.optimizing"),
    ("messageloop.1x.optimizing", "messageloop.2x.optimizing"),
    ("readloop.1x.optimizing", "readloop.2x.optimizing"),
    ("blitloop.1x.optimizing", "blitloop.2x.optimizing"),
    ("openloop.1x.optimizing", "openloop.2x.optimizing"),
    ("moduleloop.1x.optimizing", "moduleloop.2x.optimizing"),
    ("findloop.1x.optimizing", "findloop.2x.optimizing"),
    ("d3d9loop.1x.optimizing", "d3d9loop.2x.optimizing"),
    ("ddrawloop.1x.optimizing", "ddrawloop.2x.optimizing"),
    ("dsoundloop.1x.optimizing", "dsoundloop.2x.optimizing"),
    ("wndprocloop.1x.optimizing", "wndprocloop.2x.optimizing"),
    ("dibloop.1x.optimizing", "dibloop.2x.optimizing"),
    ("waveoutloop.1x.optimizing", "waveoutloop.2x.optimizing"),
    ("d3d11loop.1x.optimizing", "d3d11loop.2x.optimizing"),
    ("glloop.1x.optimizing", "glloop.2x.optimizing"),
    ("d3d8loop.1x.optimizing", "d3d8loop.2x.optimizing"),
];

/// [`LOOPS`] の同じ順の、繰り返し一回ごとの確保の回数。
pub const PER_ITERATION: [u16; 23] = [
    0,  // 状態を読むだけの API 二つ
    0,  // 空の列を覗く PeekMessageA 二つ
    0,  // 互換層を通る API
    0,  // クリティカルセクションの出入り
    0,  // VirtualAlloc と VirtualFree
    2,  // CreateFileA と WriteFile と CloseHandle
    1,  // WriteFile (ホストへ渡す内容の置き場)
    0,  // 文字コードの変換と比較と書式
    0,  // 入力とメッセージの処理
    1,  // SetFilePointer と ReadFile (ホストが返す内容の置き場)
    0,  // BitBlt と PatBlt
    0,  // GetFileAttributesA と CreateFileA と CloseHandle
    2,  // GetModuleHandleA と GetProcAddress (GetProcAddress が読む名前と DLL の名前)
    17, // FindFirstFileA と FindNextFileA と FindClose (見つけた一覧と名前)
    0,  // Direct3D 9 の一画面 (消す・描く・見せる)
    0,  // DirectDraw の一画面 (塗る・Lock・転送)
    0,  // DirectSound の位置の読み取りと Lock と Unlock
    0,  // SendMessageA・PostMessageA・TranslateMessage・DispatchMessageA とウィンドウ手続き
    0,  // StretchDIBits
    0,  // waveOut の用意・送信・位置・停止・後始末
    45, // Direct3D 11 の一画面 (消す・描く・見せる。描く命令の置き場と、描くたびに読み直す状態)
    4, // OpenGL の一画面 (消す・描く・入れ替える。頂点と切り抜きの並び)
    11, // Direct3D 8 の一画面 (消す・描く・見せる。描画のたびの頂点と状態の置き場)
];

/// 回数とともに増える確保のうち、回数によらないと見なす数 (表や列が伸びるときの取り直し)。一回ごとに一つ
/// 増減すれば差は [`CALLS`] 変わるので、これより大きく外れる。
const SPARE: i128 = 8;

/// 一回ごとの確保の回数の契約。
pub(super) const PER_ITERATION_ALLOCS: Contract = Contract {
    rule: "allocs-per-iteration",
    case: "loops",
    about: "繰り返し一回ごとの確保の回数は、書いた数 (contracts/allocs.rs の PER_ITERATION) と同じ。増えたら確保をなくし、減ったら数を下げる",
    scenarios: &["apiloop.1x.optimizing", "apiloop.2x.optimizing", "peekloop.1x.optimizing", "peekloop.2x.optimizing", "gateloop.1x.optimizing", "gateloop.2x.optimizing", "sectionloop.1x.optimizing", "sectionloop.2x.optimizing", "allocloop.1x.optimizing", "allocloop.2x.optimizing", "writeloop.1x.optimizing", "writeloop.2x.optimizing", "rewriteloop.1x.optimizing", "rewriteloop.2x.optimizing", "convertloop.1x.optimizing", "convertloop.2x.optimizing", "messageloop.1x.optimizing", "messageloop.2x.optimizing", "readloop.1x.optimizing", "readloop.2x.optimizing", "blitloop.1x.optimizing", "blitloop.2x.optimizing", "openloop.1x.optimizing", "openloop.2x.optimizing", "moduleloop.1x.optimizing", "moduleloop.2x.optimizing", "findloop.1x.optimizing", "findloop.2x.optimizing", "d3d9loop.1x.optimizing", "d3d9loop.2x.optimizing", "ddrawloop.1x.optimizing", "ddrawloop.2x.optimizing", "dsoundloop.1x.optimizing", "dsoundloop.2x.optimizing", "wndprocloop.1x.optimizing", "wndprocloop.2x.optimizing", "dibloop.1x.optimizing", "dibloop.2x.optimizing", "waveoutloop.1x.optimizing", "waveoutloop.2x.optimizing", "d3d11loop.1x.optimizing", "d3d11loop.2x.optimizing", "d3d8loop.1x.optimizing", "d3d8loop.2x.optimizing"],
    check: |table| {
        LOOPS
            .iter()
            .zip(PER_ITERATION)
            .flat_map(|((once, twice), allowed)| {
                let grown = value(table, twice, "allocs").saturating_sub(value(table, once, "allocs"));
                let written = i128::from(allowed).saturating_mul(i128::from(CALLS));
                [
                    Check { name: format!("{twice}: {CALLS} 回で増えた確保"), observed: grown, expect: Expect::AtMost(written.saturating_add(SPARE)) },
                    Check { name: format!("{twice}: 書いた数より減った確保"), observed: written.saturating_sub(grown), expect: Expect::AtMost(SPARE) },
                ]
            })
            .collect()
    },
    breaks: &[|table| nudge(table, "apiloop.2x.optimizing", "allocs", 64), |table| nudge(table, "rewriteloop.2x.optimizing", "allocs", -64)],
};

/// 確保の契約が破れたなら、破れた組 (一回と二回の場面)。他の契約なら空。
///
/// # 契約
/// - 後: 破れた確かめの名前が二回の場面で始まる組 @test(a_broken_allocation_contract_names_its_loops)
#[must_use]
pub fn allocation_scenarios(verdict: &Verdict) -> Vec<(&'static str, &'static str)> {
    if verdict.contract.rule != PER_ITERATION_ALLOCS.rule {
        return Vec::new();
    }
    LOOPS.into_iter().filter(|(_, twice)| verdict.broken().any(|check| check.name.starts_with(twice))).collect()
}
