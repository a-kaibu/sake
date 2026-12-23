//! 規則 flux-ice の自己試験: Flux を止めた書き方を一つずつ足す。

use super::apart;
use super::fielded;
use super::{arms, calls, carried, chains, closures, copies, guards, joins, kept, lending, loops, mapped, nested, nones, opaque, parts, picked, picks, slices, twice};
use crate::Repo;

/// 自己試験: module を section に分ける閉包で、残りを進める。
fn advancing(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/batch.rs", |text| {
        text.replacen("        let types = sections.section(TYPES)?;", "        let mut rest = module;\n        let mut section = |id: u8| -> Option<&'a [u8]> {\n            let (_, after) = rest.split_at_checked(usize::from(id))?;\n            rest = after;\n            Some(after)\n        };\n        let types = section(TYPES)?;", 1)
    });
}

/// 自己試験: 借りたオブジェクトの match の条件付きの腕から win.fail で抜ける。
fn guarded_fail(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdi32/api.rs", |text| {
        text.replacen("        Some(Object::Font(_, Life::Live)) =>", "        Some(Object::Palette(_)) if win.gdi32.is_stock(object) => return win.fail(env, at.thread, WinError::INVALID_FUNCTION, 0),\n        Some(Object::Font(_, Life::Live)) =>", 1)
    });
}

/// 自己試験: build script の閉包の中で、組の形の閉包の filter で選ぶ。
fn closure_tuple_filter(repo: &mut Repo) {
    repo.edit("crates/sake/build/fontlist.rs", |text| {
        format!("{text}\nfn broken(rows: &[(String, u32)]) -> usize {{\n    let count = |label: &str| rows{}name, _)| name == label).count();\n    count(\"x\")\n}}\n", ".iter().filter(|(")
    });
}

/// 自己試験: VirtualQuery の並びの長さを take_while で数える。
fn take_while_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/vm.rs", |text| format!("{text}\nfn broken(runs: &[(u32, bool)]) -> usize {{ runs.iter(){}_, kept)| *kept).count() }}\n", ".take_while(|("));
}

/// 自己試験: 字の画素の組を map で作り、filter で行の範囲に絞る。
fn map_then_filter_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdi32/text/draw.rs", |text| format!("{text}\nfn broken(lit: &[(i64, i64)]) -> usize {{ lit.iter().map(|(x, y)| (*x, *y)){}, y)| *y > 0).count() }}\n", ").filter(|(_"));
}

/// 自己試験: 同じ位置に続く最後の色を take_while と last で探す。
fn take_while_then_last(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/d2d1/ramp.rs", |text| format!("{text}\nfn broken(places: &[Real]) -> Option<&Real> {{ places.iter(){}place| place.is_zero()).last() }}\n", ".take_while(|"));
}

/// 自己試験: パスの前の字の頭を take_while と last で探す。
fn take_while_last(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/shlwapi/path/rules.rs", |text| format!("{text}\nfn broken(heads: Vec<usize>, t: usize) -> Option<usize> {{ heads.into_iter(){}t).last() }}\n", ".take_while(|&i| i < "));
}

/// 自己試験: 途中のキーを作る繰り返しで、match の値を入れ直す。
fn reassigned(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/advapi32/registry.rs", |text| {
        format!("{text}\nfn broken(registry: &mut Registry, at: KeyId) -> Result<KeyId, End> {{\n    let mut at = at;\n    at = match child(registry, \"x\", at, \"y\")? {{\n        Some(id) => id,\n        None => registry.add(at, \"y\", Known::All),\n    }};\n    Ok(at)\n}}\n")
    });
}

/// 自己試験: 入口の EFLAGS の要るビットを、組を並べる trait object を取る閉包で求める。
fn dyn_tuples(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier.rs", |text| format!("{text}\nfn broken(roots: &mut {}Value, u32)>) -> usize {{ roots.count() }}\n", "dyn Iterator<Item = ("));
}

/// 自己試験: 測った表の行を、条件付きの腕で写す。
fn guarded(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/frame.rs", |text| {
        format!("{text}\nfn broken(index: i32) -> Option<Metric> {{\n    match MEASURED_METRICS.first() {{\n        Some(metric) if metric.first <= index => Some(*metric),\n        Some(metric) if metric.last >= index => *metric,\n        _ => None,\n    }}\n}}\n")
    });
}

/// 自己試験: 測った誤りの一つを filter と map の続きで選ぶ。
fn filter_then_map(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/ctype.rs", |text| {
        format!("{text}\nfn broken(errors: &[(bool, WinError)]) -> Option<WinError> {{ errors.iter(){}holds, _)| *holds){}_, error)| error).next() }}\n", ".filter(|(", ".map(|&(")
    });
}

/// 自己試験: 表の組を一つの行の filter と、参照でない組の形の map で選んで写す。
fn filter_then_map_pairs(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/ctype.rs", |text| {
        format!("{text}\nfn broken(rows: &[(u32, bool)]) -> Option<u32> {{ rows.iter(){}_, kept)| *kept){}row, _)| *row).next() }}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 表の組を filter と map の行に分けて選んで写す。
fn filter_then_map_lines(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/ctype.rs", |text| {
        format!("{text}\nfn broken(rows: &[(u32, bool)]) -> Vec<u32> {{\n    rows.iter()\n        {}_, kept)| *kept)\n        {}row, _)| *row)\n        .collect()\n}}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 画面のモードとレートの組を flat_map と map で並べる。
fn table_pairs(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/ddraw/query.rs", |text| {
        format!("{text}\nfn broken(modes: &[u32], rates: &[u32], next: usize) -> Option<(u32, u32)> {{\n    modes.iter(){}mode| rates.iter(){}rate| (mode, rate))).nth(next)\n}}\n", ".flat_map(|&", ".map(move |&")
    });
}

/// 自己試験: 終わっていないプロセスの番号を、filter と map の続きで一行に集める。
fn filter_values(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/process.rs", |text| {
        format!("{text}\nfn broken(exits: &std::collections::BTreeMap<u32, Option<u32>>) -> Vec<u32> {{ exits.values(){}exit| exit.is_some()){}exit| exit.unwrap_or(0)).collect() }}\n", ".filter(|", ".map(|")
    });
}

/// 自己試験: 偽の記憶域のファイルの道筋を split と filter で分ける。
fn split_filter(repo: &mut Repo) {
    repo.edit("crates/sake-host-fake/src/lib.rs", |text| text.replace("self.spell(&spelled_path(path));", "self.spell(&HostPath::new(path.split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect()));"));
}

/// 自己試験: 翻訳器の XMM の欄の読み出しの並びを `a..=k` の範囲で切る。
fn inclusive_get_between(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier/xmm.rs", |text| text.replacen(".checked_add(1)?..k.checked_add(1)?)?", ".checked_add(1)?..=k)?", 1));
}

/// 自己試験: 偽の記憶域の一覧で子の道筋を ..= の範囲で切る。
fn inclusive_get(repo: &mut Repo) {
    repo.edit("crates/sake-host-fake/src/namespace.rs", |text| text.replacen(".get(..depth.saturating_add(1))", ".get(..=depth)", 1));
}

/// 自己試験: 閉包で分けたスライスの繰り返しを peekable にする。
fn split_peekable(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/inifile.rs", |text| format!("{text}\nfn broken(text: &[u16]) -> bool {{ text{}unit| *unit == 10).peekable().peek().is_some() }}\n", ".split(|"));
}

/// 自己試験: 閉包で分けたスライスの繰り返しに skip を続ける (名前の三つ目の部分、kernel32/localeid.rs)。
fn split_skip(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/inifile.rs", |text| format!("{text}\nfn broken(text: &[u16]) -> bool {{ text{}unit| *unit == 10).skip(2).next().is_some() }}\n", ".split(|"));
}

/// 自己試験: 作業の領域の 4 語を配列の形で分ける。
fn sliced(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/spi.rs", |text| format!("{text}\nfn broken(words: &[u32]) -> Option<u32> {{\n    let [left, _, _, _] = *words else {{\n        return None;\n    }};\n    Some(left)\n}}\n"));
}

/// 自己試験: CONTEXT の拡張の部分を読み込む結果を `.ok()?` で読む。
fn restore_read(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/seh/context.rs", |text| format!("{text}\nfn broken(cpu: &mut Cpu, image: &[u8; FX_BYTES]) -> Option<()> {{\n    cpu.{}image).ok()?;\n    Some(())\n}}\n", "fx_restore("));
}

/// 自己試験: 符号付きで詰める演算を、組の配列の for 文の中の for 文で書く。
fn nested_tuples(repo: &mut Repo) {
    repo.edit("crates/sake-cpu/src/sse/lanes.rs", |text| {
        format!("{text}\nfn broken(op: Mix, a: u128, b: u128, per: u32) -> u128 {{\n    let mut value = 0u128;\n    match op {{\n        Mix::PackUnsigned => {{\n            for (offset, source) in [(0, a), (per, b)] {{\n                for index in 0..per {{\n                    value = with_lane(value, Lane::B, offset + index, lane(source, Lane::B, index));\n                }}\n            }}\n        }}\n        _ => {{}}\n    }}\n    value\n}}\n")
    });
}

/// 自己試験: DLL の入口の通知を、filter と次の行の filter_map で集める。
fn filter_lines(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/modules.rs", |text| {
        format!("{text}\nfn broken(rows: &[Option<u32>]) -> Vec<u32> {{\n    rows.iter()\n        {}row| row.is_some())\n        {}row| *row)\n        .collect()\n}}\n", ".filter(|", ".filter_map(|")
    });
}

/// 自己試験: UTF-16 の名前を整数の trait object の繰り返しで受ける。
fn dyn_integers(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/process.rs", |text| {
        format!("{text}\nfn broken(units: &mut {}u16>) -> usize {{ units.count() }}\n", "dyn Iterator<Item = ")
    });
}

/// 自己試験: 空の SLIST_HEADER の注釈の配列の長さに定数の名前を書く。
fn named_length(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/interlocked.rs", |text| text.replacen("#[flux_rs::sig(fn() -> [u8; _])]", "#[flux_rs::sig(fn() -> [u8; SLIST_HEADER])]", 1));
}

/// 自己試験: 欄ごとの演算の注釈に impl Trait を書く。
fn impl_in_spec(repo: &mut Repo) {
    repo.edit("crates/sake-cpu/src/sse/lanes.rs", |text| {
        text.replacen("#[flux_rs::spec(fn(Lane, u128, u128, F) -> u128)]", "#[flux_rs::spec(fn(Lane, u128, u128, impl Fn(u64, u64) -> u64) -> u128)]", 1)
    });
}

/// 自己試験の壊し方。
/// 自己試験: ダイアログのテンプレートの語を、Option の中の配列の型紙で読む。
fn optional_array(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/dialog/template.rs", |text| format!("{text}\nfn broken(bytes: &[u8]) -> Option<u16> {{\n    {}low, high]) = bytes.get(0..2) else {{ return None }};\n    Some(u16::from_le_bytes([low, high]))\n}}\n", "let Some(&["));
}

/// 自己試験: 書体の名前の ASCII を、参照の参照の型紙の take_while で読む。
fn take_while_double_ref(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/gdi32/text/mod.rs", |text| format!("{text}\nfn broken(units: &[u16]) -> usize {{ units.iter(){}unit| unit != 0).count() }}\n", ".take_while(|&&"));
}

/// 自己試験: 開いているハンドルの指すものを、flatten して写して返す。
fn flattened_copy(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/handles.rs", |text| format!("{text}\nfn broken(slots: &[Option<u32>]) -> Vec<u32> {{ slots.iter(){}.collect() }}\n", ".flatten().copied()"));
}

/// 自己試験: プロセスを入れ替える self のメソッドに、self の欄の欄を渡して ? で抜ける。
fn self_field_call(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/procs/mod.rs", |text| text.replacen("            self.switch_to(root)?;", "            self.switch_to(self.procs.root)?;", 1));
}

/// 自己試験: 子孫をたどる山に、逆にした子の並びを写して積む。
fn collected_default(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/family.rs", |text| format!("{text}\nfn broken(pending: &mut Vec<Hwnd>, children: &[Hwnd]) {{ pending.extend(children.iter(){}) }}\n", ".rev().copied()"));
}

pub(super) const BREAKS: &[fn(&mut Repo)] = &[
    |repo| repo.edit("crates/sake-files/src/path.rs", |text| text.replacen("Ok(Cow::Owned(self.tree.program_path()?))", &["self.tree.program_path().map(", "Cow::Owned)"].concat(), 1)),
    advancing,
    borrowed_closure,
    borrowed_loop,
    calls::function_twice,
    picked::paired_samples,
    picked::taken_apart,
    picked::guarded_field,
    picked::own_iterator,
    chains::chosen,
    chains::bound,
    chains::coloured,
    chains::counted,
    chains::combined,
    chains::deep,
    chains::emptied,
    chains::divided,
    chains::filtered_flat_map,
    chains::fatal,
    chains::picked,
    chains::looked_up,
    chains::flattened,
    chains::joined,
    arms::headed,
    arms::dotted,
    arms::summed,
    chains::remembered,
    kept::broken,
    chains::runs,
    chains::guarded,
    chains::numbered,
    kept::searched,
    chains::prefixed,
    chains::zipped,
    picks::lent,
    picks::repeated,
    chains::selected,
    chains::separated,
    chains::summed,
    chains::twice,
    super::ranges::picked_bits,
    super::ranges::spread_bits,
    closures::nested_variants,
    closures::masked,
    closures::open_answer,
    mapped::extracted,
    mapped::parted,
    closure_tuple_filter,
    collected_default,
    copies::argument,
    copies::cloned,
    copies::copied,
    copies::folded,
    copies::nearest,
    copies::nested,
    copies::numbered,
    copies::ranged,
    copies::skipped,
    copies::spread,
    dyn_fn_argument,
    dyn_integers,
    dyn_tuples,
    filter_lines,
    filter_then_all,
    filter_then_all_tuple,
    filter_then_map,
    filter_then_map_lines,
    filter_then_map_pairs,
    filter_then_map_tuple,
    loops::bound_filter_then_map,
    loops::fallible_range,
    loops::searching_all,
    filter_values,
    flattened_copy,
    guarded,
    guarded_fail,
    guards::borrowed_option_pointer,
    carried::rotated,
    guards::braced_variants,
    guards::chained_field,
    guards::field,
    guards::guarded_literal,
    nones::guarded_none,
    nones::guarded_none_fields,
    nones::guarded_none_reference,
    nones::guarded_none_literal,
    nones::guarded_none_held,
    nones::guarded_none_constant,
    nones::guarded_none_tuple,
    nones::guarded_none_variant,
    guards::guarded_beside_whole_arm,
    guards::guarded_pair,
    guards::guarded_wild_arm,
    guards::guarded_wild_tuple,
    guards::literal_fields,
    fielded::nested_field,
    guards::variants,
    apart::broken,
    nested::nested_variant,
    twice::guarded,
    impl_in_spec,
    inclusive_get,
    inclusive_get_between,
    joins::borrowed,
    joins::built,
    lending::kept,
    lending::kept_elsewhere,
    lending::lent,
    slices::stacked,
    slices::suffixed,
    lifetime_in_sig,
    map_then_filter_tuple,
    named_length,
    nested_tuples,
    opaque::inferred,
    optional_array,
    matched_field,
    ranged_filter,
    reassigned,
    rest_arm,
    rest_binding,
    rest_middle,
    rest_while_let,
    restore_read,
    returned_filter,
    guarded_pair,
    fallible_lines,
    flattened_twice,
    found_struct,
    self_field_call,
    sliced,
    parts::inclusive_mut,
    parts::paired,
    parts::sliced_options,
    parts::sliced_pieces,
    parts::sliced_variant,
    split_filter,
    split_peekable,
    split_skip,
    table_pairs,
    take_while_double_ref,
    take_while_last,
    take_while_then_last,
    take_while_tuple,
    variant_write,
    borrowed_opaque,
    extended_filter,
];

/// 自己試験: 他の見えるウィンドウのスレッドを、組の形の閉包の filter と map で一行に集める。
fn filter_then_map_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/destroy.rs", |text| {
        format!("{text}\nfn broken(windows: &[(u32, u32)]) -> Vec<u32> {{ windows.iter(){}other, _)| *other != 0){}_, thread)| *thread).collect() }}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 速い経路の表で引いた頁の部分を、filter と all の続きで写す (PR #104 の flux の失敗)。
fn filter_then_all_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/dynamic/paths.rs", |text| {
        format!("{text}\nfn broken(modules: &[(String, u32)]) -> bool {{ modules.iter(){}_, loads)| *loads != 0){}stem, _)| stem.is_empty()) }}\n", ".filter(|(", ".all(|(")
    });
}

/// 自己試験: 互換層のメモリアクセスの断片を、組の形の filter と組の参照の形の all で確かめる。
fn filter_then_all(repo: &mut Repo) {
    repo.edit("crates/sake-mem/src/mem/through.rs", |text| {
        format!("{text}\nfn broken(pieces: &[(u64, usize, usize)]) -> bool {{ pieces.iter(){}_, _, bytes)| *bytes != 0){}position, _, _)| position != 0) }}\n", ".filter(|(", ".all(|&(")
    });
}

/// 自己試験: 篩型の注釈の参照に寿命を書く (PR #95 の flux の失敗)。
fn lifetime_in_sig(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/ddraw/refs.rs", |text| text.replace(&["#[flux_rs::sig(fn(&Ddraw, ", "&str, u32, u32)"].concat(), &["#[flux_rs::sig(fn(&Ddraw, &", "'static str, u32, u32)"].concat()));
}

/// 自己試験: SSE の未解釈の関数の値の名前を、閉包の trait object の引数で受け取る。
fn dyn_fn_argument(repo: &mut Repo) {
    repo.edit("crates/sake-ssa/src/smt/outcome.rs", |text| format!("{text}\nfn broken(value: Value, v: {}Value) -> String) -> String {{ v(value) }}\n", "&dyn Fn("));
}

/// 自己試験: 空白を除く繰り返しを、while let のスライスの型紙で残りを束ねて書く (PR #119 の flux の失敗、inifile.rs)。
fn rest_while_let(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(mut rest: &[u8]) -> usize {{\n    while let [_, {}] = rest {{\n        rest = tail;\n    }}\n    rest.len()\n}}\n", "tail @ .."));
}

/// 自己試験: 末尾を外すのに、スライスの型紙の途中で残りを束ねる (PR #119 の flux の失敗、inifile.rs)。
fn rest_middle(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(line: &[u8]) -> &[u8] {{\n    let [{}, 13] = line else {{ return line }};\n    head\n}}\n", "head @ .."));
}

/// 自己試験: MCI の文字列の命令の語を、残りを束ねるスライスの形で分ける。
fn rest_binding(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/winmm/mci.rs", |text| format!("{text}\nfn broken(words: &[&str]) -> usize {{\n    let [_, {}] = words else {{ return 0 }};\n    rest.len()\n}}\n", "rest @ .."));
}

/// 自己試験: 消えたデバイスの名前を、match の腕の型紙で残りを束ねて比べる (PR #119 の flux の失敗)。
fn rest_arm(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/path.rs", |text| format!("{text}\nfn broken(name: &[u8]) -> bool {{\n    match name {{\n        [b'a', {}] => rest.is_empty(),\n        _ => false,\n    }}\n}}\n", "rest @ .."));
}

/// 自己試験: プロファイラの標本の間隔を、loop の中で欄を可変で借りて書き換える (PR #108 の flux の失敗)。
fn borrowed_loop(repo: &mut Repo) {
    repo.edit("crates/sake/src/run/metered.rs", |text| {
        text.replacen(
            "if let Some(mut last) = self.observed.last_sample.take() {\n                last.since = last.since.saturating_add(ran.steps);\n                self.observed.last_sample = Some(last);\n",
            &["if let Some(last) = ", "&mut self.observed.last_sample {\n                last.since = last.since.saturating_add(ran.steps);\n"].concat(),
            1,
        )
    });
}

/// 自己試験: 仮想の時計を、列挙の腕を可変で借りて進める (PR #108 の flux の失敗)。
fn variant_write(repo: &mut Repo) {
    repo.edit("crates/sake-host-native/src/lib.rs", |text| {
        text.replacen(
            "if let Time::Virtual(time) = self.time {\n            self.time = Time::Virtual(time.slept(at));\n",
            &["if let Time::Virtual(time) = ", "&mut self.time {\n            *time = time.slept(at);\n"].concat(),
            1,
        )
    });
}

/// 自己試験: ModRM の基底がスタックのレジスタかを、直に欄へ書く (PR #254 の flux の失敗)。
fn matched_field(repo: &mut Repo) {
    repo.edit("crates/sake-cpu/src/decode.rs", |text| {
        text.replacen("cur.stack_based = on_the_stack(base);", &["cur.stack_based = ", "matches!(base, Some(Reg::Esp | Reg::Ebp));"].concat(), 1)
    });
}

/// 自己試験: MM の集まりの番号を、範囲の filter の繰り返しで返す。
fn ranged_filter(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier/mmx.rs", |text| format!("{text}\nfn broken(set: u8) -> impl Iterator<Item = u8> {{ (0u8..8){}mm| set & bit(*mm) != 0) }}\n", ".filter(move |"));
}

/// 自己試験: 写像の裏の道筋を、引数の閉包を参照で渡して付け替える (PR #181 の flux の失敗)。
fn borrowed_closure(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/mapping.rs", |text| format!("{text}\nfn broken(value: Option<u32>, change: impl Fn(u32) -> Option<u32>) -> Option<u32> {{\n    value{}change)\n}}\n", ".and_then(&"));
}

/// 自己試験: ファイルを裏にする写像を、外の道筋を持ち込む閉包の filter で返す (PR #181 の flux の失敗)。
fn returned_filter(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/mapping.rs", |text| format!("{text}\nfn broken(all: &BTreeMap<u32, u32>, least: u32) -> impl Iterator<Item = &u32> {{\n    all.values(){}value| **value >= least)\n}}\n", ".filter(move |"));
}

/// 自己試験: 128 ビットの値の簡約で、列挙の中の列挙と配列を一緒に分ける腕に条件を付ける。
fn guarded_pair(repo: &mut Repo) {
    repo.edit("crates/sake-ssa/src/ir/vector.rs", |text| text.replacen("Packed::Pick(_, [a, b]) => if a == b { Folded::Same(a.0) } else { Folded::New(self) },", &format!("Packed::Pick(_, [a, b]){}Folded::Same(a.0),", " if a == b => "), 1));
}

/// 自己試験: 出力の行の繰り返しを Result に入れて返す (PR #237 の後の main の flux の失敗)。
fn fallible_lines(repo: &mut Repo) {
    repo.edit("crates/sake/build/fold.rs", |text| format!("{text}\nfn broken(text: &str){}Iterator<Item = &str>, String> {{\n    Ok(text.lines())\n}}\n", " -> Result<impl "));
}

/// 自己試験: 書体のファイルの実体の数を、並びの並びを平らにして数える (PR #316 の flux の失敗)。
fn flattened_twice(repo: &mut Repo) {
    repo.edit("crates/sake/build/dwfonts.rs", |text| format!("{text}\nfn broken(read: &[Vec<Family>]) -> usize {{\n    read.iter().flatten(){}family| &family.fonts).count()\n}}\n", ".flat_map(|"));
}

/// 自己試験: cmap の表を、繰り返しの中で変数へ入れ直して探す (PR #316 の flux の失敗)。
fn found_struct(repo: &mut Repo) {
    repo.append("crates/sake/src/win/gdi32/text/design.rs", FOUND_STRUCT);
}

const FOUND_STRUCT: &str = "
fn broken(cmap: Reader<'_>) -> Option<Reader<'_>> {
    let mut table = None;
    for index in 0..4_usize {
        table = Some(Reader { bytes: cmap.bytes.get(index..)? });
    }
    table
}
";

/// 自己試験: 外形の行き先を、借りた外形から作って返す。
fn borrowed_opaque(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/region.rs", |text| text.replacen("#[flux_rs::spec(fn(Outline) -> _)]\nfn known(part: Outline)", &["#[flux_rs::spec(fn(", "&Outline) -> _)]\nfn known(part: &Outline)"].concat(), 1));
}

/// 自己試験: 終わりで要る値を、閉包の filter の繰り返しで足す。
fn extended_filter(repo: &mut Repo) {
    repo.edit("crates/sake-wasm/src/tier/sketch.rs", |text| text.replacen("            .chain(last.after().regs.contains(&eip).then_some(eip))\n", &["            .chain({ let mut roots = Vec::new(); roots.extend(last.after().regs.into_iter()", ".filter(|value| *value == eip)); roots })\n"].concat(), 1));
}
