//! 規則 `owners`: 決めた持ち主のファイルだけが書いてよい名前の表。
//!
//! 可視性 (`pub(in ..)`) は先祖のモジュールしか選べず、別の crate の公開の関数も囲えない。そういう名前だけを、
//! 範囲・持ち主・名前・理由の一行にして [`OWNERS`] に置く。型か可視性で囲えるものはここに足さず、そちらで囲う。
//!
//! 照らすのは註釈を除いた行で、名前は前が識別子の続きでない所だけに当たる (`step(` は `host_step(` に当たらない)。

use crate::{Repo, Report, Rule};

/// 一組の名前と、それを書いてよいファイル。
struct Owner {
    /// 調べるファイルの道筋の頭。
    scopes: &'static [&'static str],
    /// 範囲の中で書いてよいファイル。
    homes: &'static [&'static str],
    /// 名前。
    names: &'static [&'static str],
    /// 何が違反で、どう直すか。
    why: &'static str,
}

/// 翻訳の段。
const STAGES: &str = "crates/sake-wasm/src/dispatch/stages.rs";
/// 環境。
const ENV: &str = "crates/sake/src/win/env/mod.rs";

/// 既定の IME のウィンドウ。
const IME: &str = "crates/sake/src/win/user32/imewnd.rs";

/// 持ち主の表。
const OWNERS: &[Owner] = &[
    // 書き込みの内容は要求の時点の写しで、短い転送の続きとホストへの写しはバッファを共有する (レビュー ada52fb7 §2)。
    // 写した量そのものは試験 sake::copies が確保のバイト数で確かめる。
    Owner {
        scopes: &["crates/sake/src/"],
        homes: &["crates/sake/src/win/kernel32/file.rs", "crates/sake/src/trace/text.rs"],
        names: &["Payload::new("],
        why: "書き込みの内容のバッファを新しく作っている (要求を作る win/kernel32/file.rs の外では、続きもホストへの写しもバッファを共有する)",
    },
    // kome の公開の関数なので可視性では囲えない。
    Owner {
        scopes: &["crates/sake/"],
        homes: &["crates/sake-mem/src/mem/privatize.rs"],
        names: &["privatize_observed(", "prepare_privatize(", "kernel.privatize(", "kome::privatize("],
        why: "書き込み時の複製を写す kome の操作を直に呼んでいる (Backings::privatize を通し、速い経路の表と命令の見張りへ知らせる)",
    },
    // 見えるかと様式の WS_VISIBLE と、様式で隠した印は一緒に替わる (guest/restyle.golden)。
    Owner {
        scopes: &["crates/sake/src/win/user32/"],
        homes: &["crates/sake/src/win/user32/input/show.rs", "crates/sake/src/win/user32/shared/tests.rs"],
        names: &["window.visible = ", "child.visible = ", "entry.visible = ", "style |= WS_VISIBLE", "style &= !WS_VISIBLE"],
        why: "ウィンドウが見えるかを直に書いている (WS_VISIBLE や様式で隠した印とずれる。input/show.rs の関数で見せるか隠す)",
    },
    // クラスを消すときに追加のバイトを残すと、同じアトムで登録し直したクラスに前の中身が出る。
    Owner {
        scopes: &["crates/sake/src/win/user32/"],
        homes: &["crates/sake/src/win/user32/class.rs"],
        names: &["classes.remove(", "class_bytes.remove(", "class_bytes.insert("],
        why: "クラスか追加のバイトの片方だけを足すか消している (登録は class.rs の register、消すのは Local::drop_class で、共に変える)",
    },
    // SetWindowPos の活性化は、前面を他のアプリに残す (guest/sdlwindow・widewin・bgiwin・bgigrow の golden)。
    Owner {
        scopes: &["crates/sake/src/win/user32/place.rs", "crates/sake/src/win/user32/place/"],
        homes: &[],
        names: &["Effect::Activate(", "Place::Front"],
        why: "SetWindowPos で前面を取っている (Windows の SetWindowPos は活性にするだけで、前面は他のアプリのまま。input::activated_steps に Place::Behind を渡す)",
    },
    // 区切りの型は実行統括の側 (run/slice.rs) にあり、session が run を使う一方向 (構造レビュー 86fb192 の段階 3)。
    Owner {
        scopes: &["crates/sake/src/run.rs", "crates/sake/src/run/"],
        homes: &[],
        names: &["session::"],
        why: "実行統括が session を使っている: 区切りの型は run の側 (run/slice.rs) に置き、session が run を使う一方向にする",
    },
    // 参照実行器の区切りが最適化の段のブロックと違うと、ブロックの途中の命令が冷たい入口になり、一つの周を途中の命令ごとに訳し直す。
    Owner {
        scopes: &[STAGES],
        homes: &[],
        names: &["ends_block"],
        why: "参照実行器を baseline の区切りで止めている (持ち上げと同じ sake_ssa::lift::Extent で決める)",
    },
    // 区切りを調べた解読を捨てて読み直すと、翻訳する価値の低いコードほど二度解読する (レビュー 4db864a F04)。
    Owner {
        scopes: &[STAGES],
        homes: &[],
        names: &["fetch_decode(", "step("],
        why: "命令を読み直している (decode_at で一度だけ解読し、その結果を step_decoded へ渡す)",
    },
    // 表に無いハンドルには、既定の IME のウィンドウのようにゲストが作っていない生きたウィンドウもある。答えを作る所を一つにして、
    // それを無いウィンドウと取り違える前に止める (user32/imewnd.rs の absent)。
    Owner {
        scopes: &["crates/sake/src/win/"],
        homes: &["crates/sake/src/win/error.rs", IME],
        names: &["WinError::INVALID_WINDOW_HANDLE", "code::<1400>"],
        why: "無いウィンドウの答え (ERROR_INVALID_WINDOW_HANDLE) を直に作っている: user32/imewnd.rs の missing か absent を通し、既定の IME のウィンドウを無いウィンドウと取り違えない",
    },
    // 今の制御語の精度と覚えた入口から x87 の値の形を選ぶのは Translator::build だけ。直に持ち上げると、64 ビットの精度のプログラムの
    // ブロックが倍精度の形になり、計算のたびに参照実行器へ抜ける (吉里吉里2 の体験版で 3,200 万命令に 400 万回)。
    Owner {
        scopes: &["crates/sake-wasm/src/dispatch.rs", "crates/sake-wasm/src/dispatch/"],
        homes: &["crates/sake-wasm/src/dispatch/split.rs"],
        names: &["lift(", ".compiler("],
        why: "最適化の段のブロックを Translator::build を通さずに作っている (x87 の値の形を今の精度から選ばないので、計算のたびに参照実行器へ抜ける)",
    },
    // 隠していない下位桁あふれは、正確で小さすぎる結果でも起きる。丸めた結果の例外の欄だけを見ると、参照実行器が指数をずらした値を書いて
    // 例外を待たせる所で、普通の値を返して走り続ける。
    Owner {
        scopes: &["crates/sake-wasm/src/"],
        homes: &[],
        names: &["rounded.raised,", "rounded.raised)", "rounded.raised.", "rounded.raised;"],
        why: "丸めた結果の例外を制御語なしで読んでいる (Rounded::raised_under(制御語) を使う: 隠していない下位桁あふれは正確な小さすぎる結果でも起きる)",
    },
    // OS のホストは sake-host-native、試験の偽のホストは sake-host-fake。実行時は境界を定めるだけ (構造レビュー 86fb192 の段階 3-3)。
    Owner {
        scopes: &["crates/sake/src/"],
        homes: &[
            "crates/sake/src/host/borrow.rs",
            "crates/sake/src/host/mod.rs",
            "crates/sake/src/trace/recorder.rs",
            "crates/sake/src/trace/replayer.rs",
            "crates/sake/src/trace/scripted.rs",
        ],
        names: &[
            "Storage for ", "Namespace for ", "Transfers for ", "Clock for ", "Console for ", "Control for ", "Speaker for ", "Screen for ", "Browser for ", "Input for ", "Host for ",
            "Services for ", "Immediate for ",
        ],
        why: "実行時の中でホストの境界を実装している: OS のホストは sake-host-native、試験の偽のホストは sake-host-fake に置く",
    },
    // 同じ範囲を GDI・整列の鍵・変換の三か所に書いていた。実機の表と同じことは、build.rs の作る const の assert が cp932.rs の
    // is_lead についてだけ確かめる。証明は比べる相手として自分で書く。
    Owner {
        scopes: &["crates/sake/src/"],
        homes: &["crates/sake/src/win/kernel32/codepage/cp932.rs", "crates/sake/src/win/kernel32/sortkey/proofs.rs"],
        names: &["0x81..=0x9F | 0xE0..=0xFC"],
        why: "932 の先頭のバイトの範囲を書き直している (実機の表と照らした kernel32::codepage::cp932::is_lead を使う)",
    },
    // CPU ごとの crate が自分のメモリの境界を定めると、メモリを貸す側が CPU の数だけ実装を持つ。番地の幅は型の引数で選ぶ。
    Owner {
        scopes: &["crates/"],
        homes: &["crates/sake-isa/src/lib.rs", "crates/sake-lint/src/owners.rs"],
        names: &["enum Cause ", "struct MemFault", "trait Bus", "struct Gate"],
        why: "CPU に依らない語彙 (Cause・MemFault・Bus・Gate) を定め直している (sake-isa の型を番地の型の引数つきで使う)",
    },
    // Arm64 の番地の上の 8 ビットは札で、メモリの経路へは渡さない。
    Owner {
        scopes: &["crates/sake-arm64/src/"],
        homes: &["crates/sake-arm64/src/exec.rs", "crates/sake-arm64/src/exec/tests.rs"],
        names: &["bus.load(", "bus.store("],
        why: "番地の札を除かずにメモリに触れている (exec.rs の load_data・store_data を通す)",
    },
    // 足跡の 2 × 2 画素は、番号を数え始める所ではなく描く先の偶数番目から始まる (docs/measured/d3d8.md の D3D8.TEX.QUAD)。
    Owner {
        scopes: &["crates/sake-raster/src/fixed3d/"],
        homes: &["crates/sake-raster/src/fixed3d/plane.rs"],
        names: &["& !1", "| 1)"],
        why: "足跡の画素の組を番号の下の桁から作っている (描く先に揃う組の初めは fixed3d/plane.rs の paired だけが作る)",
    },
    // 実機の向きの長さの逆数は区切りごとの直線で、平方根の逆数とは最後の桁が違う (docs/measured/d3d8.md の D3D8.VERTEX.UNIT)。
    // 他のファイルは、点の大きさ・霧の隔たり・異方性の足跡の長さで、測った答えが平方根と一致する。
    Owner {
        scopes: &["crates/sake-raster/src/fixed3d/"],
        homes: &["crates/sake-raster/src/fixed3d/length.rs", "crates/sake-raster/src/fixed3d/vertex.rs", "crates/sake-raster/src/fixed3d/process.rs", "crates/sake-raster/src/fixed3d/aniso.rs"],
        names: &["sqrt()"],
        why: "向きの長さを平方根で求めている (実機は区切りごとの直線の表で逆数を作る。fixed3d/length.rs の unit か rooted を使う)",
    },
    // AddRef・Release の間に失敗すると、錠と作りかけの配列の後始末が要る。それを覚えているのは手順の積み重ねだけ。
    Owner {
        scopes: &["crates/sake/src/win/oleaut32/"],
        homes: &["crates/sake/src/win/oleaut32/errinfo.rs", "crates/sake/src/win/oleaut32/object.rs", "crates/sake/src/win/oleaut32/work.rs"],
        names: &["Method::", "Reply::Call("],
        why: "オブジェクトの関数を直に呼んでいる (oleaut32/work.rs の Op::Keep・Op::Release を積み、失敗したときの後始末を Errand に任せる)",
    },
];

/// 行 `code` に `name` が、識別子の続きでない所から現れるか。
fn names(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| !code[..at].ends_with(|before: char| before.is_ascii_alphanumeric() || before == '_'))
}

/// 表の名前は持ち主のファイルだけが書く。
fn owners(repo: &Repo, report: &mut Report) {
    for owner in OWNERS {
        for scope in owner.scopes {
            for (path, line, code) in repo.code_lines(scope, owner.homes) {
                if owner.names.iter().any(|name| names(code, name)) {
                    report.add(path, line, owner.why);
                }
            }
        }
        for path in owner.homes.iter().chain(owner.scopes.iter().filter(|scope| !scope.ends_with('/'))) {
            if !repo.has(path) {
                report.add(path, 1, "持ち主の表 (sake-lint の owners.rs) のファイルが無い (移したら表を直す)");
            }
        }
    }
}

/// 規則 owners と、それが検出しなければならない壊し方 (表の行ごとに一つ以上)。
pub(crate) const RULE: Rule = Rule {
    id: "owners",
    kind: crate::Kind::Structure,
    about: "可視性で囲えない名前 (書き込みの内容の写し・書き込み時の複製・実行統括から session・段の中の解読のし直し・無いウィンドウの答え・ウィンドウが見えるか・SetWindowPos の前面・最適化の段の持ち上げ・丸めた結果の例外・実行時の中のホストの実装・932 の先頭のバイトの範囲・CPU に依らない語彙・Arm64 の札を除かないアクセス・足跡の画素の組・向きの長さの逆数) は、表で決めた持ち主のファイルだけが書く",
    check: owners,
    breaks: &[
        // 光への向きの長さを平方根で割る。
        |repo| repo.append("crates/sake-raster/src/fixed3d/light.rs", "fn way(square: f32) -> f32 { 1.0 / square.sqrt() }"),
        // 続きを作るときに残りを新しいバッファへ写す。
        |repo| repo.edit("crates/sake/src/host/mod.rs", |text| text.replacen("                data: data.skip(usize::try_from(done).ok()?)?,", "                data: Payload::new(data.bytes().get(usize::try_from(done).ok()?..)?.to_vec()),", 1)),
        // ホストへ渡す前に内容を写し直す。
        |repo| repo.edit("crates/sake/src/run/io.rs", |text| text.replacen("                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);", "                let transfer = match transfer { crate::host::Transfer::Write { file, offset, data } => crate::host::Transfer::Write { file, offset, data: crate::host::Payload::new(data.bytes().to_vec()) }, read @ crate::host::Transfer::Read { .. } => read };\n                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);", 1)),
        // 環境から kome の差し替えを直に呼ぶ。
        |repo| repo.edit(ENV, |text| text.replacen("self.backings.privatize(self.kernel,", "kome::privatize_observed(self.kernel,", 1)),
        // カーネルの差し替えの準備を直に呼ぶ。
        |repo| repo.edit(ENV, |text| text.replacen("let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);\n        let range", "let page = addr.get() & !u64::from(sake_guestmem::PAGE - 1);\n        let _ = self.kernel.prepare_privatize(process);\n        let range", 1)),
        |repo| repo.append("crates/sake/src/run/io.rs", "use crate::session::Flow;"),
        |repo| repo.append("crates/sake/src/run.rs", "fn flow() -> super::session::Flow { super::session::Flow::default() }"),
        |repo| repo.edit(STAGES, |text| text.replacen("let reach = decoded.inst().map_or(", "let reach = sake_cpu::exec::fetch_decode(bus, cpu.eip).map_or(", 1)),
        |repo| repo.edit(STAGES, |text| text.replacen("extent.take(inst.op)", "if crate::translate::ends_block(inst.op) { Reach::Last } else { Reach::Inside }", 1)),
        |repo| repo.edit(STAGES, |text| text.replacen("match step_decoded(cpu, bus, decoded) {", "match sake_cpu::exec::step(cpu, bus) {", 1)),
        |repo| repo.edit("crates/sake-wasm/src/dispatch/load.rs", |text| text.replacen("self.build(bus, next, gate, shape, meter)", "super::stages::lift(bus, next, gate, &crate::compiler::Compiler::default(), &mut self.stats, meter)", 1)),
        |repo| repo.edit("crates/sake-wasm/src/dispatch.rs", |text| text.replacen("|| self.build(bus, eip, gate, remembered, meter)", "|| lift(bus, eip, gate, self.heads.get_or_insert_with(|| Heads::new(limit)), shape, &mut self.stats, meter)", 1)),
        |repo| repo.edit("crates/sake-wasm/src/float.rs", |text| text.replacen("rounded.raised_under(control)", "rounded.raised", 1)),
        |repo| repo.edit("crates/sake/src/host/fake.rs", |_| "pub struct FakeHost;\nimpl Clock for FakeHost {\n}\n".to_owned()),
        |repo| repo.edit("crates/sake/src/win/user32/msg.rs", |text| text.replacen("return super::imewnd::missing(ctx, hwnd.0, FALSE)", "return ctx.fail(crate::win::error::WinError::INVALID_WINDOW_HANDLE, FALSE)", 1)),
        // 見えるかだけを替える。
        |repo| repo.append("crates/sake/src/win/user32/place/style.rs", "const fn hide(window: &mut Window) { window.visible = false; }"),
        // WS_VISIBLE だけを下ろす。
        |repo| repo.edit("crates/sake/src/win/user32/input/apply.rs", |text| text.replacen("Effect::Hide(hwnd) => show::conceal(user, hwnd)?,", "Effect::Hide(hwnd) => window.style &= !WS_VISIBLE,", 1)),
        // クラスだけを消し、追加のバイトを残す。
        |repo| repo.edit("crates/sake/src/win/user32/api.rs", |text| text.replacen("local.drop_class(atom)", "local.classes.remove(&atom)", 1)),
        // SetWindowPos の列で前面を取る。
        |repo| repo.edit("crates/sake/src/win/user32/place/offscreen.rs", |text| text.replacen("input::Place::Behind", "input::Place::Front", 1)),
        |repo| repo.append("crates/sake/src/win/user32/place.rs", "const fn front(handle: Hwnd) -> Step { Step::Effect(Effect::Activate(handle)) }"),
        |repo| repo.append("crates/sake/src/run.rs", "impl<'a> crate::host::Storage for Disk<'a> {\n}"),
        |repo| repo.append("crates/sake/src/session.rs", "    impl super::host::Input for Keys {}"),
        |repo| repo.append("crates/sake/src/win/gdi32/text/encoding.rs", "const fn lead(byte: u8) -> bool { matches!(byte, 0x81..=0x9F | 0xE0..=0xFC) }"),
        |repo| repo.append("crates/sake-cpu/src/exec.rs", "pub trait Bus64 { fn load(&mut self, addr: u64, out: &mut [u8]) -> bool; }"),
        |repo| repo.edit("crates/sake-arm64/src/exec/memory.rs", |text| text.replacen("load_data(bus, at, &mut out)", "bus.load(at, &mut out)", 1)),
        // 足跡の画素の組を、ビューポートから数えた番号で揃える。
        |repo| repo.edit("crates/sake-raster/src/fixed3d/segment.rs", |text| text.replacen("let first = paired(at, base);", "let first = f32::from(at & !1) + 0.5;", 1)),
        // VARIANT のオブジェクトを、手順に積まずに放す。
        |repo| repo.append("crates/sake/src/win/oleaut32/variant.rs", "const RELEASE: super::object::Method = super::object::Method::Release;"),
        // 持ち主のファイルを移して表を直さない。
        |repo| repo.remove("crates/sake-mem/src/mem/privatize.rs"),
    ],
};
