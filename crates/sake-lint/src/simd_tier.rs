//! 最適化の段の MMX と SSE2 の 128 ビットの命令は、参照実行器へ抜けずに Wasm の中で計算する。計算の結果の番人は、下に溢れたかも
//! しれない結果を通さない。
//!
//! 画素の周はこれらの命令を一つでも参照実行器に任せると、周ごとにブロックを抜けて数倍遅くなる (体験版 b502 は 6 億命令のうち
//! 2 億 1 千万命令が MMX で、体験版 2199 は 1469 万回が SSE2 の画像の合成で参照実行器に戻っていた)。命令ごとの翻訳で参照実行器へ
//! 抜ける所は、x86 に無い欄の幅を表 (`int`・`mix`) が拒むところだけにする。値の正しさと、表が解読できる全ての形に命令を持つ
//! ことは差分試験が守る。

use crate::{Repo, Report, Rule};

/// MMX の命令ごとの翻訳。
const MMX: &str = "crates/sake-wasm/src/tier/effect/mmx.rs";
/// SSE2 の 128 ビットの命令ごとの翻訳。
const VECTOR: &str = "crates/sake-wasm/src/tier/effect/vector.rs";
/// 参照実行器へ抜ける番号。
const LEAVE: &str = "Code::Interpret";
/// 表が命令を持たないか、x86 に無い欄の幅で抜ける形。
const REFUSED: [&str; 3] = ["let Some(sequence) = ", "None => return ", "Vector::Mix(Mix::PackSigned(Lane::B | Lane::Q)) => return "];
/// SSE の計算の番人。
const GUARD: &str = "crates/sake-wasm/src/tier/effect/guard.rs";

/// 命令ごとの翻訳で参照実行器へ抜けるのは、表が命令を持たないところだけ。
fn simd_in_tier(repo: &Repo, report: &mut Report) {
    for path in [MMX, VECTOR] {
        for (line, content) in (1usize..).zip(repo.text(path).lines()) {
            if content.contains(LEAVE) && !REFUSED.iter().any(|refused| content.contains(refused)) {
                report.add(path, line, format!("持ち上げた SIMD の命令が `{LEAVE}` で参照実行器へ抜ける: 画素の周が周ごとにブロックを抜けて遅くなる。Wasm の SIMD で計算する"));
            }
        }
    }
}

/// 自己試験: PSADBW の計算を、参照実行器へ抜ける道に戻す。
fn differences_leave(repo: &mut Repo) {
    repo.edit(MMX, |text| text.replace("=> self.mmx_differences(k, x, dst, src),", "=> return self.exit(before, step, Code::Interpret),"));
}

/// 自己試験: MMX のシフトを、参照実行器へ抜ける道に戻す。
fn shifts_leave(repo: &mut Repo) {
    repo.edit(MMX, |text| text.replace("=> self.mmx_shift(k, x, (op, lane), dst, count),", "=> return self.exit(before, step, Code::Interpret),"));
}

/// 自己試験: PACKUSWB の計算を、参照実行器へ抜ける道に戻す。
fn packs_leave(repo: &mut Repo) {
    repo.edit(VECTOR, |text| text.replace("=> pair(self, &[I::I8x16NarrowI16x8U]),", "=> return self.exit(before, step, Code::Interpret),"));
}

/// 命令ごとの翻訳の規則。
pub(crate) const RULE: Rule = Rule {
    id: "simd-in-tier",
    kind: crate::Kind::Structure,
    about: "最適化の段の MMX と SSE2 の 128 ビットの命令ごとの翻訳 (crates/sake-wasm の tier/effect の mmx.rs と vector.rs) は、持ち上げた命令を参照実行器へ抜けずに計算する",
    check: simd_in_tier,
    breaks: &[differences_leave, shifts_leave, packs_leave],
};

/// `text` の中の `name` という関数の本体 (次の `fn` の前まで)。
///
/// # 契約
/// - 後: 関数があれば、その名前から次の関数の前までの文
fn body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(name)?;
    Some(rest.split_once(" fn ").map_or(rest, |(body, _)| body))
}

/// 結果の番人 (`shape_normal`・`shape_between`) は、下の境ちょうどの値を通さない: 最小の正規化数ちょうどの結果は、それより小さい
/// 値を切り上げたもの (UE を立てる) かもしれない。
fn strict_guard(repo: &Repo, report: &mut Report) {
    let text = repo.text(GUARD);
    let strict = body(text, "fn shape_normal(").is_some_and(|normal| normal.contains("self.shape_between(") && !normal.contains(".ge"));
    let between = body(text, "fn shape_between(").is_some_and(|between| between.contains("self.op(c.gt)") && !between.contains(".ge"));
    if !strict || !between {
        report.add(GUARD, 1, "結果の番人が下の境ちょうどの値を通す: 切り上げて最小の正規化数になった結果の UE を落とす。`shape_between` の「より大きい」で比べる".to_owned());
    }
}

/// 自己試験: 下の境を「以上」で比べる形に戻す。
fn bound_included(repo: &mut Repo) {
    repo.edit(GUARD, |text| text.replace("self.op(c.gt)", "self.op(c.ge)"));
}

/// 自己試験: 結果の番人が自分で「以上」で比べる形に戻す。
fn bound_compared_in_place(repo: &mut Repo) {
    repo.edit(GUARD, |text| text.replace("self.shape_between(shape, local, smallest);", "self.op(smallest);\n        self.op(compare(shape).ge);"));
}

/// 結果の番人の規則。
pub(crate) const GUARD_RULE: Rule = Rule {
    id: "underflow-guard",
    kind: crate::Kind::Structure,
    about: "SSE の計算の結果の番人は、最小の正規化数ちょうどの結果を参照実行器に任せる (切り上げで UE が立つかもしれない)",
    check: strict_guard,
    breaks: &[bound_included, bound_compared_in_place],
};

/// Wasm の作り方の設定。
const CONFIG: &str = ".cargo/config.toml";
/// Wasm にする crate の根。
const NODE: &str = "crates/sake-node/src/lib.rs";
/// 設定の中の、SIMD の命令で作る指定。
const FEATURE: &str = "[target.wasm32-unknown-unknown]\nrustflags = [\"-C\", \"target-feature=+simd128\"]";
/// SIMD の命令なしで作ることを止める条件。
const REFUSES: &str = "#[cfg(all(target_family = \"wasm\", not(target_feature = \"simd128\")))]\ncompile_error!(";

/// Wasm は SIMD の命令で作り、そうでない作り方はコンパイルの誤りになる。
fn wasm_simd(repo: &Repo, report: &mut Report) {
    if !repo.text(CONFIG).contains(FEATURE) {
        report.add(CONFIG, 1, "Wasm を SIMD の命令で作る指定が無い: 写しと画素の周が一バイトずつになり、動画の再生が遅くなる".to_owned());
    }
    if !repo.text(NODE).contains(REFUSES) {
        report.add(NODE, 1, "SIMD の命令なしの Wasm がコンパイルの誤りにならない: 環境変数の RUSTFLAGS は設定を黙って置き換える".to_owned());
    }
}

/// 自己試験: 設定から SIMD の指定を消す。
fn feature_dropped(repo: &mut Repo) {
    repo.edit(CONFIG, |text| text.replace("target-feature=+simd128", "opt-level=3"));
}

/// 自己試験: SIMD の命令なしの Wasm を許す。
fn refusal_dropped(repo: &mut Repo) {
    repo.edit(NODE, |text| text.replace("not(target_feature = \"simd128\")", "target_feature = \"relaxed-simd\""));
}

/// Wasm の作り方の規則。
pub(crate) const WASM_RULE: Rule = Rule {
    id: "wasm-simd",
    kind: crate::Kind::Structure,
    about: "Wasm (sake-node) は .cargo/config.toml の指定で SIMD の命令を使って作り、SIMD の命令なしではコンパイルの誤りになる",
    check: wasm_simd,
    breaks: &[feature_dropped, refusal_dropped],
};
