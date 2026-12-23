//! PR と main の push は変えた所に関わる検査だけを走らせ、main の全ての検査は毎朝走らせる (こた 2026-12-22「リンター、テスト、
//! win も変更したとこだけでいいやろ」「朝のほうが良いわ 6時とか」)。
//!
//! 選んで走らせる検査は、選び方が壊れると何も調べずに緑になる。次の繋がりが切れることを止める。
//!
//! - ci.yml のジョブは、scope (scripts/ci/affected.py jobs) がその名前で要ると答えたときに走る。scope が失敗すれば run も失敗
//!   する (出力を `| tee` に通すと、失敗しても空の答えで成功し、後のジョブが黙って飛ぶ)。
//! - 変更の起点 (`CHECK_BASE`) を読む検査のジョブは、その前に scripts/ci/check-base.sh で起点を決める。PR と push の他の run
//!   では空で、検査は空なら全てを走らせる。
//! - 途中結果を引き継ぐジョブは、戻した後に `build_cache.py fresh` で時刻を直し、main の run が毎回残す。毎朝の run だけが残すと、
//!   夕方の PR は一日分の変更を作り直した (2026-12-22、変わったファイル 700〜940 個で試験のビルドに 3 分)。全てを走らせる run は一から作る。
//! - 残す前に試験の実行ファイルを消す (`build_cache.py trim`)。置き場は 10 GB で、main の run 一回分が 7 GB あったときは、リンターの分が
//!   消されて PR が一から作り直した (2026-12-22、78 秒)。依存が変わる前の古い写しも同じ段で消す (main の run を重ねるうちに sake の写しが
//!   四つになり、2.1 GB を戻すだけで 35 秒かかっていた)。
//! - Chrome で動かす製品 (wasm) も途中結果を crate ごとに引き継ぐ。配る設定を変えないので、増分ビルドの設定は渡さない (`fresh shipped`)。
//! - 選んだ試験のある crate だけを、crate の中の LTO なしで作り、crate sake の型の検査は 4 本のスレッドで進める。sake の単体試験は
//!   ライブラリの中に作り、sake を一度だけコンパイルする (crates/sake-unit)。
//! - 選んだものだけを作る main の run の途中結果も残すので、build_cache.py はファイルごとに中身を初めて見た時刻を持ち運ぶ
//!   (一律に昔の時刻へ戻すと、作らなかった古い試験を新しいと見誤る)。
//! - Windows のジョブの Python は、どの段でも UTF-8 で書く (既定の 1252 では、選んだ数を日本語で出す行で落ちる)。
//! - 毎朝の run (nightly.yml) は ci.yml を全件で走らせ、試験と証明の表を作り直し、どれが落ちても Issue にする。変異試験は
//!   その後に、枠の半分より少ない数ずつ走らせる (同時に全てを出すと、PR の検査と表が何十分も待つ)。
//! - Flux は、変えていないソースの篩型を信じて (`-Finclude-trusted`) 使う。外すだけでは、変えたソースが他の crate の項目を使うと
//!   誤りになる。build.rs が作る表の static は信じるとしても検査するので (75〜130 秒)、作るソースを変えた表だけを集まりに入れる
//!   (毎朝は全て。2026-12-22、ゲストの一覧を作る sake-testkit の build.rs を変えただけの PR が、sake の書体の表まで検査していた)。
//!   `-Finclude` が一つも無いと全てを検査するので、検査するソースの無い run にも集まりを一つ渡す。
//! - main の run のジョブ flux-main と kani-main ([`HANDED`]) が、道具 (Flux をソースから作ると約 3 分半) と途中結果を残し、PR の flux と kani は
//!   両方を引き継いで変えた crate だけを作り直す (2026-12-22、依存と kome を毎回一から作って 50 秒と 25 秒かけていた)。main の push が
//!   どちらも走らせず、PR が残していたときは、残したものが他の PR から見えなかった。
//! - 性能のゲートと体験版は、その基準・台本・測る仕掛けを変えた PR と毎朝だけ走らせる (こた 2026-12-22「もっと！ドラスティックに」。
//!   どちらも 6〜9 分かかり、製品を変えた全ての PR で走らせていた)。
//! - Windows の実機のジョブは、変えたゲストと、前に動かすゲストだけを native-guest で作る。道具は main の run が源のハッシュの名前で残し、PR は
//!   Rust のツールチェーンも入れない (2026-12-22、ツールチェーンと途中結果の用意に 40 秒、全てのゲストを sake-testkit に埋め込むのに 30〜50 秒かけて
//!   いた)。sake の実ホストは別のジョブ (sake-windows) にする (実機の比較が sake のリリースのビルドを 1〜2 分半待っていた)。
//! - Windows の sake の実ホストと本物の Arm の Linux の照合 ([`DAILY`]) は、毎朝の run の途中結果から変えた所だけを作り直す (手元の Linux で、一から
//!   94 秒が 8 秒になる)。
//! - 選んだ試験が一つも無ければ、試験のジョブを始めない (2026-12-22、五つに二つの PR が、途中結果を戻すだけに 80 秒と枠を一つ使っていた)。
//! - 選び方の自己試験 (test_affected.py・test_build_cache.py・test_cache_store.py) を CI が走らせる。
//! - Windows でだけ作られる製品のコードは sake-host-native にだけ置く: sake の実ホストを Windows で動かすのは、この crate
//!   (affected.py の `HOST`) を変えたときと毎朝だけ。

use crate::scope::FLUX_SH;
use crate::{Repo, Report, Rule};

const CI: &str = ".github/workflows/ci.yml";
const NIGHTLY: &str = ".github/workflows/nightly.yml";
const AFFECTED: &str = "scripts/ci/affected.py";
const CHECK_BASE: &str = "scripts/ci/check-base.sh";
/// scope の答えで走るジョブ。
const CHOSEN: [&str; 10] = ["test", "windows", "sake-windows", "trials", "oracle", "bench", "kani", "flux", "wasm", "arm64"];
/// oracle の、変えた方の組だけの段: (段の走らせるもの, 答え)。
const ORACLES: [(&str, &str); 4] = [
    ("        run: scripts/ci/oracle.sh\n", "oracle-cpu"),
    ("        run: cargo test --release --locked --manifest-path checks/testfloat/Cargo.toml\n", "oracle-cpu"),
    ("        run: sh checks/sst/build.sh && cargo test --release --locked --manifest-path checks/sst/Cargo.toml\n", "oracle-cpu"),
    ("        run: sh checks/win32-types/build.sh check\n", "oracle-types"),
];
/// 命令の試験が動かす crate を全て含む (sake-x64 と sake-isa を変えた PR が、命令を実機と比べていなかった)。
const ORACLE_CRATES: &str = "    \"oracle-cpu\": r\"^(?:crates/sake-(?:cpu|x64|isa|harness)/|";
/// Chrome で動かす製品は main の push でも作る。
const WASM_ON_PUSH: &str = "needs.scope.outputs.checked == 'true'";
/// Chrome で動かす製品を検査する段と、main の push と作り方を変えた PR で、配る設定で作る段。
const WASM_CHECK: &str = "        run: CARGO_INCREMENTAL=1 CARGO_PROFILE_DEV_DEBUG=0 cargo clippy -p sake-node --target wasm32-unknown-unknown --locked -- -D warnings\n";
const WASM: &str = "        if: github.event_name != 'pull_request' || needs.scope.outputs.shipped == 'true'\n        run: cargo build -p sake-node --target wasm32-unknown-unknown --release --locked\n";
/// 配る設定のまま作るジョブの、途中結果の時刻を直す段。
const SHIPPED: &str = " -B scripts/ci/build_cache.py fresh shipped\n";
/// ジョブの中で変えた所だけを選ぶ検査: (ジョブ, 走らせる段, 選ぶ台本, 選ぶ呼び出し)。
const SELECTING: [(&str, &str, &str, &str); 6] = [
    ("lint", "run: scripts/ci/test.sh lint", "scripts/ci/test.sh", "affected.py lint \"$CHECK_BASE\""),
    ("test", "run: scripts/ci/test.sh product", "scripts/ci/test.sh", "affected.py tests \"$CHECK_BASE\""),
    ("windows", "run: scripts/ci/windows.sh", GUESTS_SH, "affected.py windows \"$CHECK_BASE\""),
    ("sake-windows", "run: scripts/ci/sake-windows.sh", GUESTS_SH, "affected.py windows \"$CHECK_BASE\""),
    ("flux", "run: scripts/ci/flux.sh", "scripts/ci/flux.sh", "affected.py flux \"$CHECK_BASE\""),
    ("kani", "run: python3 -B scripts/ci/kani.py \"$CHECK_BASE\"", "scripts/ci/kani.py", "affected.select_proofs("),
];
/// PR は合流のコミットとその親だけを取り出す (全ての枝の履歴を取ると 7〜9 秒)。main の push は、最後に成功した run のコミットまで辿る。
const DEPTH: &str = "fetch-depth: ${{ github.event_name == 'pull_request' && 2 || 0 }}\n";
/// 途中結果を引き継ぐジョブ。
const KEPT: [&str; 7] = ["lint", "clippy", "test", "windows", "sake-windows", "wasm", "arm64"];
/// 性能のゲートと体験版を走らせる変更 (製品のソースは入らない)。
const RARE: [&str; 2] = [
    "        \"trials\": trials(change) != set(),\n",
    "        \"bench\": matches(change, r\"^(?:Cargo\\.toml$|\\.cargo/config\\.toml$|rust-toolchain\\.toml$|node/bench|crates/sake-(?:bench|census|wasmi)/|docs/(?:bench|memory-budget)\\.json|scripts/ci/bench)\"),\n",
];
/// 途中結果を残す段は main の run だけ (PR が残すと、他の PR から見えないものが置き場を埋める)。
const SAVED: &str = "if: \"!cancelled() && github.ref == 'refs/heads/main'\"\n        uses: actions/cache/save@";
/// 多くの試験を分けて走らせるジョブは、初めの組だけが残す (どの組も同じものを作る)。
const SAVED_ONCE: &str = "if: \"!cancelled() && github.ref == 'refs/heads/main' && startsWith(matrix.share, '0/')\"\n        uses: actions/cache/save@";
/// 試験と clippy のジョブは、ほとんどの PR が使わない wasm32 の途中結果を持ち運ばない。
const TRIMMED_HOST: &str = " -B scripts/ci/build_cache.py trim host\n";
/// 残す前に、試験の実行ファイルを消す。
const TRIMMED: &str = " -B scripts/ci/build_cache.py trim";
/// 実機で一つに 7〜18 秒かかるゲストは、標本に選ばない。
const QUICK: &str = "spread([name for name in shared if name not in SLOW])";
/// 途中結果の古い写しを消すとき、残すライブラリが使うものと、外の crate のものは残す (消すと、それに依存する全てを run ごとに作り直す)。
const NEWEST: &str = "            if key[0] not in ours or key not in newest and latest[compiled] - changed_at(record) < RETIRED:\n";
/// 試験の build.rs の依存を、試験の使う同じ crate と別に作る設定と、それより後の cargo。
const HOST_APART: [&str; 4] = ["\nexport CARGO_PROFILE_TEST_BUILD_OVERRIDE_CODEGEN_UNITS=255\n", "\n    cargo nextest run \"${packages[@]}\" --locked --no-run \"${profile[@]}\"\n", "\n    cargo nextest run \"${packages[@]}\" --locked --profile ci \"${profile[@]}\" \"${filters[@]}\" ", "\n    cargo test \"${documented[@]}\" --locked --doc \"${profile[@]}\"\n"];
/// ただし、作った後にソースの変わったものは、前の依存で作った使わない crate が挙げ続けていても残さない。
const USED: &str = "                if (used := named.get(wanted)) and used not in live and not outdated(root, used):\n";
/// 選んだ試験のある crate だけを作る。
const PICKED: [(&str, &str); 4] = [
    (AFFECTED, "        target = f\"--bin={name.removeprefix('bin/')}\" if name.startswith(\"bin/\") else f\"--test={name}\" if name else \"--lib\"\n"),
    (AFFECTED, "        packages[group] |= {*shared, f\"--package={krate}\", target}\n"),
    ("scripts/ci/test.sh", "    mapfile -t packages < \"$chosen/$1.packages\"\n"),
    ("scripts/ci/test.sh", "    mapfile -t filters < \"$chosen/$1.filters\"\n"),
];
/// sake の単体試験は、ライブラリの中に作って (feature `unit`) 走らせ、sake を一度だけコンパイルする。
const ONCE: [(&str, &str); 6] = [
    (AFFECTED, "\nLINKED = (\"sake\", \"sake-unit::unit\", \"sake-unit/linked\")\n"),
    (AFFECTED, "        binary = runner if listed == whole else listed\n"),
    ("scripts/ci/test.sh", "    export RUSTC_WRAPPER=\"$PWD/scripts/ci/rustc-parallel.sh\"\n"),
    ("scripts/ci/test.sh", "    profile=(--config 'profile.test.package.sake.opt-level=0')\n"),
    ("crates/sake/src/lib.rs", "#[cfg(feature = \"unit\")]\n#[macro_use]\nextern crate sake_unit_macros;\n"),
    (PARALLEL_SH, "    *\" --crate-name sake \"*' feature=\"unit\" '*) RUSTC_BOOTSTRAP=sake exec \"$@\" -Zthreads=4 -Zinline-mir=yes -Zmir-opt-level=2 --cfg test --cap-lints allow ;;\n"),
];
/// 引き継ぐ途中結果のビルドは、crate の中の LTO をしない。
const NO_LTO: &str = "\"CARGO_PROFILE_TEST_LTO\": \"off\"";
/// crate sake の型の検査を並べて進める台本を、途中結果を引き継ぐビルドに渡す。
const PARALLEL: &str = "({} if shipped else SETTINGS) | ({\"RUSTC_WRAPPER\": str(root / PARALLEL)} if posix else {})";
const PARALLEL_SH: &str = "scripts/ci/rustc-parallel.sh";
/// clippy の規則は、ライブラリの源を全て含む単体試験の形だけで見て、ライブラリの形は rustc の警告だけを見る。
const LINTED_ONCE: &str = "    \"clippy-driver \"*\" crates/sake/src/lib.rs \"*\" --test \"*) RUSTC_BOOTSTRAP=sake exec \"$@\" -Zthreads=4 ;;\n    \"clippy-driver \"*\" crates/sake/src/lib.rs \"*) shift && RUSTC_BOOTSTRAP=sake exec \"$@\" -Zthreads=4 -D warnings ;;\n";
const THREADS: &str = "    *\" --crate-name sake \"*) RUSTC_BOOTSTRAP=sake exec \"$@\" -Zthreads=4 ;;\n";
const BUILD_CACHE: &str = "scripts/ci/build_cache.py";
/// ファイルごとに持ち運ぶ時刻。
const SEEN: &str = "    seen = {path: now if path in moved else before[path][0] for path in ";
/// scope の答えを出す段。失敗をそのまま段の失敗にする。
const ANSWER: &str = "          python3 -B scripts/ci/affected.py jobs \"$CHECK_BASE\" > jobs.txt\n";
/// Flux が、変えていないソースの篩型を信じる旗。
const TRUSTED: &str = "[f\"-Finclude-trusted=glob:{path}\" for path in trusted]";
/// build.rs の作る表は、作るソースを変えたものだけを検査する。検査するソースが無くても集まりを一つ渡す。
const TABLES: &str = "    tables = [f\"target/**/{name}\" for name in sorted(generated(change))]\n    return [f\"-Finclude=glob:{path}\" for path in [*files, *tables] or [\"target/none\"]] + ";
const TRUSTED_SOURCES: &str = "    trusted = [*rest(change.root / \"crates\")]\n";
/// Flux の道具のキャッシュの鍵。
const TOOL_KEY: &str = "          key: ${{ steps.tool.outputs.key }}\n";
/// main の run のジョブ `名前-main` が道具と途中結果を残し、PR のジョブが引き継ぐ検査: (ジョブ, 道具を入れる台本, PR で走らせる段, main で走らせる段)。
const HANDED: [(&str, &str, &str, &str); 2] = [
    ("flux", "scripts/ci/flux-tool.sh", "run: scripts/ci/flux.sh\n", "run: scripts/ci/flux.sh\n"),
    ("kani", "scripts/ci/kani-install.sh", "run: python3 -B scripts/ci/kani.py \"$CHECK_BASE\"\n", "run: python3 -B scripts/ci/kani.py build\n"),
];
/// Kani のコンパイラーに渡さない、途中結果を引き継ぐビルドの設定。
const KANI_ENV: &str = "    for name in (\"CARGO_INCREMENTAL\", \"RUSTC_WRAPPER\"):\n        os.environ.pop(name, None)\n";
const KANI_PY: &str = "scripts/ci/kani.py";
const KANI_INSTALL: &str = "scripts/ci/kani-install.sh";
/// 入っている Kani は取り寄せ直さない。
const KANI_READY: &str = "if [ ! -x \"$home/bin/cbmc\" ] || [ ! -x \"$home/toolchain/bin/cargo\" ]; then\n    cargo-kani kani setup\nfi\n";
/// Flux の検査器は増分ビルドの設定を受けない (道具を作る前に外す)。`cargo flux` は、戻したキャッシュの中の実行ファイルを使う。
const TOOL_PATH: &str = "export CARGO_INCREMENTAL=0\nunset RUSTC_WRAPPER\nscripts/ci/flux-tool.sh\nsysroot=\"${FLUX_HOME:-$HOME/.flux}/sysroot\"\n";
const TOOL_BIN: &str = "\nexport PATH=\"$sysroot/bin:$PATH\"\n";
/// Windows の sake の実ホストは、毎朝の run の途中結果から変えた所だけを作り直す。
const HOSTED: [&str; 2] = ["\nexport CARGO_PROFILE_RELEASE_LTO=off\n", "cargo build -q --locked --release -p sake-cli\n"];
/// たまにしか使わない途中結果は、毎朝の run だけが残す。main の push ごとに残すと、一回に 1.5 GB が置き場 (10 GB) を溢れさせ、よく使う
/// Flux と Kani の道具を追い出した (2026-12-23、PR の flux が毎回 3 分かけて道具を作り直していた)。
const DAILY: [&str; 2] = ["sake-windows", "arm64"];
const SAVED_DAILY: &str = "if: \"!cancelled() && github.ref == 'refs/heads/main' && env.CHECK_BASE == ''\"\n        uses: actions/cache/save@";
/// Flux の道具を残す前に外す部品と、道具と別に残すツールチェーン。
const FLUX_TOOL: &str = "scripts/ci/flux-tool.sh";
const FLUX_LEAN: &str = "    rustup component remove --toolchain \"$made\" \"${extra[@]}\"\n";
const FLUX_KEPT: &str = "            ~/.flux\n            ~/.rustup/toolchains/nightly-*\n";
const SAKE_WINDOWS_SH: &str = "scripts/ci/sake-windows.sh";
/// Windows の二つのジョブが読み込む手順。
const GUESTS_SH: &str = "scripts/ci/windows-guests.sh";
/// ゲストを作って動かす道具は、源のハッシュの名前で残したものがあれば作らない。
const NATIVE_GUEST_SH: &str = "scripts/ci/native-guest.sh";
const TOOL_READY: [&str; 3] = ["key=\"$(git rev-parse HEAD:crates/sake-guestbuild ", "\nif [ ! -x \"$tool\" ]; then\n", "rustup toolchain install\n"];
/// 実機のジョブに要らないもの (Rust の用意と、全てのゲストを自分に埋め込む sake-testkit)。
const HEAVY: [&str; 3] = ["rustup toolchain install", "cargo ", "sake-testkit"];
const WINDOWS_SH: &str = "scripts/ci/windows.sh";
/// 選んだゲストを作る間に、前に動かす二つのゲストを動かす所と、道具の源の外に置く DLL の一覧を読む所。
const FIRST_DURING_BUILD: [(&str, &str); 3] = [
    (WINDOWS_SH, "    start_first_inputs\n    started=$SECONDS\n    list_guests \"$native\" --near\n"),
    (WINDOWS_SH, "    finish_first_inputs\n    compare_native \"$native\"\n"),
    ("crates/sake-guestbuild/src/guests.rs", "    let imported: Vec<(PathBuf, PathBuf)> = dlls(guest)?\n"),
];
/// 選び方の自己試験の段。
const SELF_TESTS: &str = "        run: python3 -B scripts/ci/test_affected.py && python3 -B scripts/ci/test_build_cache.py && python3 -B scripts/ci/test_cache_store.py\n";
/// 1:43 JST (日曜は週次)。GitHub が 3 時間から 6 時間遅らせて始めるので、朝 6 時ごろに走る。
const MORNING: &str = "    - cron: \"43 16 * * 0-5\"\n";
/// 変異試験は表と全件の検査の後 (どれが落ちても走る)。
const AFTER_MAPS: &str = "    needs: [plan, checks, maps]\n    if: \"!cancelled() && needs.plan.result == 'success' && needs.plan.outputs.count != '0'\"\n";
/// 毎朝の run の繋がり: (行, 切れると起きること)。
const NIGHTLY_LINES: [(&str, &str); 11] = [
    (MORNING, "1:43 JST (遅れて朝 6 時ごろに始まる時刻) に置いていない"),
    ("    uses: ./.github/workflows/ci.yml\n", "ci.yml の全てのジョブを走らせない"),
    ("        run: python3 -B scripts/ci/test_map.py run \"$PART\" target/reached", "試験ごとに通った関数を記録しない"),
    ("        if: \"!cancelled()\"\n        run: tar -czf reached.tar.gz -C target reached\n", "落ちた試験が一つあると、通った試験の記録も捨てる"),
    ("    needs: map\n    if: \"!cancelled()\"\n", "落ちた試験が一つあると表を作り直さず、古い表で選び過ぎる"),
    ("          python3 -B scripts/ci/test_map.py join target/maps/tests.json.gz reached\n", "試験の表を作らない"),
    ("        run: python3 -B scripts/ci/kani.py map target/maps/proofs.json.gz\n", "証明の表を作らない"),
    ("      max-parallel: 2\n      matrix:\n        part: [\"1/4\", \"2/4\", \"3/4\", \"4/4\"]\n", "表の四つの組を同時に出す (遅れて昼に始まると、PR の検査が待つ)"),
    (AFTER_MAPS, "変異試験を表と全件の検査より先に出す (枠を塞ぎ、表が待つ)"),
    ("      fail-fast: false\n      max-parallel: 4\n      matrix:\n        shard: ${{ fromJSON(needs.plan.outputs.shards) }}\n", "変異試験の全ての shard を同時に出す (20 個の枠を塞ぎ、PR の検査が待つ)"),
    ("    needs: [checks, map, maps, plan, mutants_diff, records, sail, ship]\n    if: \"!cancelled()\"\n", "落ちたジョブを Issue にしない"),
];
/// PR の起点は、試す合流のコミットの main の側の親。
const MERGED_ONTO: &str = "    pull_request) base=\"$(git rev-parse --verify \"HEAD^2^{commit}\" > /dev/null && git rev-parse \"HEAD^1\")\" ;;\n";
/// イベントが知らせる合流先。PR を開いた後の main を含まないことがある。
const STALE_BASE: &str = "pull_request.base.sha";
/// PR と push の他の run の起点は空。
const EVERYTHING: &str = "    *) base=\"\" ;;\n";
/// Windows でだけ作られる製品のコードを置ける所。
const WINDOWS_HOME: &str = "crates/sake-host-native/";

/// Windows のジョブの全ての段の Python の文字コード。
const UTF8: &str = "      PYTHONUTF8: \"1\"\n";

/// 台本に要る行: (台本, 行, 無いと起きること)。
const LINES: [(&str, &str, &str); 13] = [
    (CI, "          TRIALS_ONLY: ${{ needs.scope.outputs.chosen-stages }}\n", "PR が変えていない体験版の題名の画面も確かめる (一本に 10 分まで)"),
    (CI, "      RUSTC_WRAPPER: ${{ github.workspace }}/scripts/ci/rustc-parallel.sh\n      CARGO_PROFILE_RELEASE_LTO: \"off\"\n", "体験版の sake を一つのスレッドの型の検査で作る (20 秒長い)"),
    (AFFECTED, "re.fullmatch(r\"docs/trial-(?:bench|input)/([0-9a-f]+)\\.(?:tsv|txt)\", path)) and change.new(path)}\n", "PR が変えていない体験版の基準も動かす (19 本で 5 分半)"),
    (CI, "        if: \"!cancelled() && needs.scope.outputs.chosen-trials != ''\"\n", "動かす体験版が無くても継続ベンチの段を走らせる"),
    (CI, "          TRIALS_ONLY: ${{ needs.scope.outputs.chosen-trials }}\n", "PR が変えていない体験版の基準も動かす (19 本で 5 分半)"),
    (CI, "        if: needs.scope.outputs.kikizake == 'true'\n        run: python3 scripts/ci/kikizake.py target/kikizake-src\n", "固定した版も照らし方も変えない PR で Windows の記録と照らす (5 分)"),
    ("scripts/ci/kikizake.py", "    with ThreadPoolExecutor(os.cpu_count()) as pool:\n", "Windows の記録との照合を一つずつ順に動かす (並べると四分の一)"),
    (BUILD_CACHE, SEEN, "変わらないファイルの時刻を、その中身を初めて見た時刻に戻さない (作り直していない試験を新しいと見誤る)"),
    (BUILD_CACHE, NEWEST, "今も使う途中結果を古い写しとして消す (proc-macro2 などを消し、それに依存する全てを run ごとに 10 秒かけて作り直していた)"),
    (BUILD_CACHE, USED, "今も使う途中結果を古い写しとして消す (proc-macro2 などを消し、それに依存する全てを run ごとに 10 秒かけて作り直していた) か、もう使わない sake の写しを二つも三つも残す (置き場から Flux の道具を追い出し、PR の flux が 3 分長くなった)"),
    (AFFECTED, QUICK, "Windows の実機の標本に、一つで 7〜18 秒かかるゲストを選ぶ (変えたときと毎朝だけ動かす)"),
    (BUILD_CACHE, NO_LTO, "途中結果を引き継ぐビルドが crate の中の LTO をする (変えていない所の機械語まで作り直し、sake の作り直しが二倍かかる)"),
    (AFFECTED, TRUSTED, "Flux が変えていないソースの篩型を信じない (他の crate の項目を使う変更が誤りになる)"),
];

/// ジョブの本文 (`  名前:` から次のジョブまで)。
fn job<'a>(text: &'a str, name: &str) -> &'a str {
    let Some((_, rest)) = text.split_once(&format!("\n  {name}:\n")) else { return "" };
    let mut end = 0_usize;
    for line in rest.split_inclusive('\n') {
        if line.starts_with("  ") && !line.starts_with("   ") && line.trim_end().ends_with(':') {
            break;
        }
        end = end.saturating_add(line.len());
    }
    rest.get(..end).unwrap_or(rest)
}

/// `steps` がこの順に本文に出る。
fn in_order(body: &str, steps: &[&str]) -> bool {
    let mut rest = body;
    steps.iter().all(|step| rest.split_once(step).is_some_and(|(_, after)| {
        rest = after;
        true
    }))
}

/// 試験のジョブは、選んだ試験の crate だけを作り、sake を一度だけコンパイルする。oracle は変えた方の組だけを走らせる。
fn built_once(repo: &Repo, report: &mut Report) {
    for (run, name) in ORACLES {
        let output = format!("      {name}: ${{{{ steps.jobs.outputs.{name} }}}}\n");
        let chosen = format!("        if: needs.scope.outputs.{name} == 'true'\n{run}");
        if !job(repo.text(CI), "scope").contains(&output) || !job(repo.text(CI), "oracle").contains(&chosen) {
            report.add(CI, 1, format!("oracle の段 ({}) が scope の答え ({name}) で走らない", run.trim()));
        }
    }
    if !repo.text(AFFECTED).contains(ORACLE_CRATES) {
        report.add(AFFECTED, 1, "命令の試験の動かす crate を変えた PR が、命令を実機と比べない");
    }
    if ["test", "clippy"].iter().any(|name| !job(repo.text(CI), name).contains(TRIMMED_HOST)) {
        report.add(CI, 1, "試験か clippy のジョブが wasm32 の途中結果 (740 MB と 490 MB) を残す (ほとんどの PR が使わずに戻す。wasm32 はジョブ wasm が残す)");
    }
    if !in_order(repo.text("scripts/ci/test.sh"), &HOST_APART) {
        report.add("scripts/ci/test.sh", 1, "試験の build.rs の依存を、試験の使う同じ crate と別に作らないか、cargo ごとに違う設定を渡す (選んだ試験と doctest の組み合わせで作り方が変わり、sake の全てをもう一度作って 77 秒かかる)");
    }
    for (path, line) in PICKED {
        if !repo.text(path).contains(line) {
            report.add(path, 1, "選んだ試験のある crate だけを作らない (`--workspace --lib` は、選んでいない全ての crate の単体試験まで作る)");
        }
    }
    for (path, line) in ONCE {
        if !repo.text(path).contains(line) {
            report.add(path, 1, "sake の単体試験を、試験の実行ファイルとして作る (sake の全てを二度コンパイルし、PR の試験が 40 秒長くなる)");
        }
    }
}

/// 変えた所だけを走らせる CI と、毎朝の全件の約束。
pub fn changed_only(repo: &Repo, report: &mut Report) {
    let ci = repo.text(CI);
    if [WASM_CHECK, WASM, WASM_ON_PUSH].iter().any(|part| !job(ci, "wasm").contains(part)) {
        report.add(CI, 1, "Chrome で動かす製品 (sake-node の wasm32) を、PR で検査しないか、main の push で配る設定で作らない (wasm32 のコンパイラだけが止まる計算を見つけない)");
    }
    if !job(ci, "scope").contains(ANSWER) {
        report.add(CI, 1, "scope が affected.py の失敗を段の失敗にしない (答えが空のまま成功すると、後のジョブが黙って飛ぶ)");
    }
    for name in CHOSEN {
        let answer = format!("needs.scope.outputs.{name} == 'true'");
        let output = format!("      {name}: ${{{{ steps.jobs.outputs.{name} }}}}\n");
        if !job(ci, name).lines().any(|line| line.starts_with("    if: ") && line.contains(&answer)) || !job(ci, "scope").contains(&output) {
            report.add(CI, 1, format!("ジョブ {name} が scope の答え ({answer}) で走らない"));
        }
        if !repo.text(AFFECTED).contains(&format!("        \"{name}\": ")) {
            report.add(AFFECTED, 1, format!("ジョブ {name} が要るかを答えない (答えが無いと、ジョブが黙って飛ぶ)"));
        }
    }
    for (name, step, script, choice) in SELECTING {
        if !in_order(job(ci, name), &[DEPTH, "run: scripts/ci/check-base.sh\n", step]) {
            report.add(CI, 1, format!("ジョブ {name} が、変更の起点を決めてから (check-base.sh) `{step}` を走らせない"));
        }
        if !repo.text(script).contains(choice) {
            report.add(script, 1, format!("変えた所だけを選ぶ呼び出し `{choice}` が無い"));
        }
    }
    for name in KEPT {
        let restore = "        if: env.CHECK_BASE != ''\n        uses: actions/cache/restore@";
        let key = format!("          restore-keys: target-{name}-\n");
        let save = format!("          key: target-{name}-${{{{ github.run_id }}}}\n");
        // 配る設定で作るジョブには、機械語の分け方を変える増分ビルドの設定を渡さない。
        let fresh = if name == "wasm" { SHIPPED } else { " -B scripts/ci/build_cache.py fresh\n" };
        let saved = if name == "test" { SAVED_ONCE } else if DAILY.contains(&name) { SAVED_DAILY } else { SAVED };
        let steps = ["run: scripts/ci/check-base.sh\n", restore, &key, fresh, TRIMMED, saved, &save];
        if !in_order(job(ci, name), &steps) {
            report.add(CI, 1, format!("ジョブ {name} の途中結果の引き継ぎが、起点・戻す・時刻を直す (fresh)・試験の実行ファイルを消す (trim)・main の run だけが残す の順でない"));
        }
    }
    if !repo.text(BUILD_CACHE).contains(PARALLEL) || !repo.text(PARALLEL_SH).contains(THREADS) {
        report.add(PARALLEL_SH, 1, "crate sake の型の検査を一つのスレッドで進める (sake の作り直しが三割長くなる)");
    }
    if !repo.text(PARALLEL_SH).contains(LINTED_ONCE) {
        report.add(PARALLEL_SH, 1, "clippy が、sake のライブラリと単体試験の形の両方で同じ規則を順に見る (clippy のジョブが 10 秒長くなる)");
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        for (at, _) in text.lines().enumerate().filter(|(_, line)| line.contains("cfg(not(test))")) {
            report.add(path, at.saturating_add(1), "cfg(not(test)) の源は clippy の規則が見ない (scripts/ci/rustc-parallel.sh は単体試験の形だけを clippy で見る)。試験でも同じ源を使う");
        }
    }
    for (path, line, why) in LINES {
        if !repo.text(path).contains(line) {
            report.add(path, 1, why);
        }
    }
    built_once(repo, report);
    if ["windows", "sake-windows"].iter().any(|name| !job(ci, name).split_once("    steps:\n").is_some_and(|(settings, _)| settings.contains(UTF8))) {
        report.add(CI, 1, "Windows のジョブの全ての段の Python を UTF-8 にしない (PYTHONUTF8、既定の 1252 は日本語の行で落ちる)");
    }
    if [TABLES, TRUSTED_SOURCES].iter().any(|line| !repo.text(AFFECTED).contains(line)) {
        report.add(AFFECTED, 1, "build.rs の作る表を、作るソースを変えていない PR でも Flux で検査する (毎朝の run が全てを検査する)");
    }
    for (name, install, run, build) in HANDED {
        let make = format!("run: {install}\n");
        let keep = "      - if: steps.kept.outputs.cache-hit != 'true'\n        uses: actions/cache/save@";
        let tool = ["uses: actions/cache/restore@", TOOL_KEY];
        let prefix = format!("          restore-keys: target-{name}-\n");
        let restore = ["        if: env.CHECK_BASE != ''\n        uses: actions/cache/restore@", &prefix, " -B scripts/ci/build_cache.py fresh\n"];
        let save = format!("          key: target-{name}-${{{{ github.run_id }}}}\n");
        let main: Vec<&str> = [&["github.ref == 'refs/heads/main'\n", "run: scripts/ci/check-base.sh\n"], &tool[..], &[&make, keep, TOOL_KEY], &restore, &[build, TRIMMED, SAVED, &save]].concat();
        if !in_order(job(ci, &format!("{name}-main")), &main) {
            report.add(CI, 1, format!("main の run の {name}-main が、無い道具を入れて残し、途中結果を引き継いで残していない (PR の {name} が毎回一から作る)"));
        }
        if !in_order(job(ci, name), &[&tool[..], &restore, &[run]].concat()) {
            report.add(CI, 1, format!("{name} が、{name}-main の残した道具と途中結果を引き継いでいない (毎回一から作る)"));
        }
    }
    if !repo.text(KANI_PY).contains(KANI_ENV) || !repo.text(KANI_INSTALL).contains(KANI_READY) {
        report.add(KANI_PY, 1, "Kani が、途中結果の引き継ぎの増分ビルドの設定を外さないか、入っている道具を取り寄せ直す (PR ごとに 10 秒)");
    }
    if !in_order(repo.text(FLUX_SH), &[TOOL_PATH, TOOL_BIN, "\nRUSTFLAGS=\"-L $lib\" cargo flux "]) {
        report.add(FLUX_SH, 1, "増分ビルドの設定を外してから (検査器は受けない)、cargo flux を、flux-main の残した ~/.flux の中から見つけない (~/.cargo/bin の写しはキャッシュに無く、PR の flux が全て落ちる)");
    }
    if !in_order(repo.text(SAKE_WINDOWS_SH), &HOSTED) {
        report.add(SAKE_WINDOWS_SH, 1, "Windows の sake の実ホストを crate の中の LTO で作る (変えていない所の機械語まで作り直す)");
    }
    if !in_order(repo.text(FLUX_TOOL), &["cargo xtask install", FLUX_LEAN]) || ci.matches(FLUX_KEPT).count() != 3 {
        report.add(FLUX_TOOL, 1, "Flux の道具と一緒に、作るときだけ要る部品か rust-toolchain.toml のコンパイラを残す (760 MB が置き場を溢れさせ、PR の flux が毎回 3 分かけて道具を作り直していた)");
    }
    let steps = job(ci, "windows").lines().filter(|line| !line.trim_start().starts_with('#'));
    if FIRST_DURING_BUILD.iter().any(|(path, wanted)| !repo.text(path).contains(wanted)) {
        report.add(WINDOWS_SH, 1, "初めに入力を送る二つのゲストを、選んだゲストを作る間に動かさないか、ゲストの DLL の一覧を native-guest の源に書いている (DLL を足す PR ごとに道具の作り直しで 30 秒)");
    }
    let heavy = [WINDOWS_SH, GUESTS_SH].into_iter().flat_map(|path| repo.text(path).lines()).filter(|line| !line.starts_with('#')).chain(steps);
    if !in_order(repo.text(NATIVE_GUEST_SH), &TOOL_READY) || heavy.into_iter().any(|line| HEAVY.iter().any(|tool| line.contains(tool))) {
        report.add(NATIVE_GUEST_SH, 1, "Windows の実機のジョブが、変えたゲストを作るだけのために Rust のツールチェーンを入れるか、sake-testkit を作る (PR ごとに 1〜2 分)");
    }
    if RARE.iter().any(|line| !repo.text(AFFECTED).contains(line)) {
        report.add(AFFECTED, 1, "性能のゲートと体験版を、その基準・台本・測る仕掛けを変えたときだけに限っていない (製品の変更の影響は毎朝の run が確かめる)");
    }
    if !ci.contains(SELF_TESTS) {
        report.add(CI, 1, "CI が検査の選び方の自己試験を走らせていない");
    }
    if !repo.text(CHECK_BASE).contains(EVERYTHING) {
        report.add(CHECK_BASE, 1, "PR と push の他の run で起点を空にしない (毎朝の run が全てを走らせない)");
    }
    if !repo.text(CHECK_BASE).contains(MERGED_ONTO) || ci.contains(STALE_BASE) {
        report.add(CHECK_BASE, 1, format!("PR の起点が、試す合流のコミットの main の側の親でない ({STALE_BASE} は PR を開いたときの古い main のことがあり、他の PR の変更まで確かめ直す)"));
    }
    let nightly = repo.text(NIGHTLY);
    for (line, why) in NIGHTLY_LINES {
        if !nightly.contains(line) {
            report.add(NIGHTLY, 1, format!("毎朝の run が{why}"));
        }
    }
    for (path, line, code) in repo.code_lines("crates/", &[]) {
        let windows = code.contains("cfg(windows)") || code.contains("cfg(target_os = \"windows\")") || code.contains("cfg!(windows)");
        if windows && !path.starts_with(WINDOWS_HOME) && !path.starts_with("crates/sake-lint/") {
            report.add(path, line, format!("Windows でだけ作られるコードは {WINDOWS_HOME} に置く (PR の Windows の検査は、この crate を変えたときだけ sake を Windows で動かす)"));
        }
    }
}

/// ジョブ `name` の中の `from` を `to` にする。
fn in_job(repo: &mut Repo, name: &str, from: &str, to: &str) {
    repo.edit(CI, |text| {
        let body = job(text, name);
        text.replacen(body, &body.replacen(from, to, 1), 1)
    });
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "changed-only",
    kind: crate::Kind::Structure,
    about: "PR と main の push は変えた所に関わる検査だけを走らせ (scripts/ci/affected.py)、main の全ての検査は毎朝走らせる: 性能のゲートと体験版はその基準・台本・測る仕掛けを変えた PR と毎朝だけ走らせ、ジョブは scope の答えで走って scope の失敗は run の失敗になり、選ぶ検査は変更の起点を決めてから走り、途中結果は中身を初めて見た時刻に直してから使って main の run だけが残し、毎朝の run は全件を走らせて選ぶための表を作り直し、落ちれば Issue にする。製品のソースを変えた PR は Chrome で動かす製品 (sake-node の wasm32) を配る設定で作る。選び方の自己試験を CI が走らせ、Windows のジョブの Python は UTF-8 で書き、Windows でだけ作られる製品のコードは sake-host-native にだけ置く",
    check: changed_only,
    breaks: &[
        |repo| repo.edit(CI, |text| text.replace(ANSWER, "          python3 -B scripts/ci/affected.py jobs \"$CHECK_BASE\" | tee jobs.txt\n")),
        |repo| repo.edit(CI, |text| text.replace(" && needs.scope.outputs.windows == 'true'", "")),
        |repo| repo.edit(AFFECTED, |text| text.replace("trials(change) != set()", "True")),
        |repo| repo.edit(AFFECTED, |text| text.replace("docs/trial-(?:bench|input)/([0-9a-f]+)", "docs/trial-(?:bench)/([0-9a-f]+)")),
        |repo| in_job(repo, "trials", "      RUSTC_WRAPPER: ${{ github.workspace }}/scripts/ci/rustc-parallel.sh\n", ""),
        |repo| in_job(repo, "trials", "${{ needs.scope.outputs.chosen-stages }}", "ALL"),
        |repo| in_job(repo, "trials", "chosen-trials != ''", "trials != ''"),
        |repo| in_job(repo, "trials", "${{ needs.scope.outputs.chosen-trials }}", "ALL"),
        |repo| in_job(repo, "trials", "        if: needs.scope.outputs.kikizake == 'true'\n        run: python3 scripts/ci/kikizake.py", "        run: python3 scripts/ci/kikizake.py"),
        |repo| repo.edit("scripts/ci/kikizake.py", |text| text.replace("ThreadPoolExecutor(os.cpu_count())", "ThreadPoolExecutor(1)")),
        |repo| in_job(repo, "wasm", " --release --locked", " --locked"),
        |repo| in_job(repo, "wasm", WASM_CHECK, "        run: true\n"),
        |repo| in_job(repo, "wasm", " || needs.scope.outputs.shipped == 'true'", ""),
        |repo| in_job(repo, "wasm", WASM_ON_PUSH, "needs.scope.outputs.ready == 'true'"),
        |repo| repo.edit(AFFECTED, |text| text.replace("        \"wasm\": ", "        \"node\": ")),
        |repo| repo.edit(CI, |text| text.replace("      flux: ${{ steps.jobs.outputs.flux }}\n", "")),
        |repo| repo.edit(AFFECTED, |text| text.replace("        \"kani\": ", "        \"proofs\": ")),
        |repo| repo.edit(AFFECTED, |text| text.replace(&format!(" + {TRUSTED}"), "")),
        |repo| repo.edit(AFFECTED, |text| text.replace(TRUSTED_SOURCES, "    trusted = [*rest(change.root / \"crates\"), \"target/**\"]\n")),
        |repo| repo.edit(AFFECTED, |text| text.replace("sorted(generated(change))", "[\"**\"]")),
        |repo| repo.edit(AFFECTED, |text| text.replace(" or [\"target/none\"]", "")),
        |repo| in_job(repo, "flux-main", "uses: actions/cache/save@", "uses: actions/cache/restore@"),
        |repo| repo.edit(FLUX_SH, |text| text.replace("unset RUSTC_WRAPPER\n", "")),
        |repo| repo.edit(KANI_PY, |text| text.replace(KANI_ENV, "    if True:\n")),
        |repo| repo.edit(KANI_INSTALL, |text| text.replace(KANI_READY, "cargo-kani kani setup\n")),
        |repo| in_job(repo, "kani-main", "kani.py build", "kani.py"),
        |repo| in_job(repo, "kani", "          restore-keys: target-kani-\n", ""),
        |repo| in_job(repo, "flux-main", SAVED, "if: false\n        uses: actions/cache/save@"),
        |repo| in_job(repo, "flux", "          restore-keys: target-flux-\n", ""),
        |repo| repo.edit(FLUX_SH, |text| text.replace(TOOL_BIN, "\n")),
        |repo| in_job(repo, "flux", TOOL_KEY, "          key: flux-tool\n"),
        |repo| in_job(repo, "test", "run: scripts/ci/check-base.sh", "run: true"),
        |repo| in_job(repo, "flux", DEPTH, "\n"),
        |repo| in_job(repo, "lint", DEPTH, "fetch-depth: 0\n"),
        |repo| repo.edit(GUESTS_SH, |text| text.replace("affected.py windows", "affected.py jobs")),
        |repo| in_job(repo, "arm64", SAVED_DAILY, SAVED),
        |repo| in_job(repo, "sake-windows", SAVED_DAILY, SAVED),
        |repo| repo.edit(FLUX_TOOL, |text| text.replace(FLUX_LEAN, "")),
        |repo| in_job(repo, "flux-main", FLUX_KEPT, "            ~/.flux\n            ~/.rustup/toolchains/*\n"),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace(" and not outdated(root, used)", "")),
        |repo| repo.edit(SAKE_WINDOWS_SH, |text| text.replace("export CARGO_PROFILE_RELEASE_LTO=off\n", "")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("    start_first_inputs\n    started", "    started")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replace("    finish_first_inputs\n    compare", "    compare")),
        |repo| repo.edit("crates/sake-guestbuild/src/guests.rs", |text| text.replace(" = dlls(guest)?\n", " = [\"kernel32\"]\n")),
        |repo| repo.edit(NATIVE_GUEST_SH, |text| text.replace("if [ ! -x \"$tool\" ]; then", "if true; then")),
        |repo| in_job(repo, "windows", "      - run: python -B scripts/ci/build_cache.py fresh\n", "      - run: python -B scripts/ci/build_cache.py fresh\n      - run: rustup toolchain install\n"),
        |repo| repo.append(GUESTS_SH, "cargo run -p sake-testkit --bin sake-guest -- \"$out\"\n"),
        |repo| in_job(repo, "sake-windows", UTF8, ""),
        |repo| repo.edit("scripts/ci/kani.py", |text| text.replace("affected.select_proofs(", "all_proofs(")),
        |repo| in_job(repo, "lint", " -B scripts/ci/build_cache.py fresh", " --version"),
        |repo| in_job(repo, "test", TRIMMED, " --version\n"),
        |repo| in_job(repo, "wasm", SHIPPED, " -B scripts/ci/build_cache.py fresh\n"),
        |repo| in_job(repo, "windows", "        if: env.CHECK_BASE != ''\n", ""),
        |repo| in_job(repo, "oracle", "needs.scope.outputs.oracle-types == 'true'\n        run: sh", "needs.scope.outputs.oracle-cpu == 'true'\n        run: sh"),
        |repo| repo.edit(AFFECTED, |text| text.replace("sake-(?:cpu|x64|isa|harness)/", "sake-(?:cpu|harness)/")),
        |repo| in_job(repo, "test", TRIMMED_HOST, " -B scripts/ci/build_cache.py trim\n"),
        |repo| in_job(repo, "clippy", TRIMMED_HOST, " -B scripts/ci/build_cache.py trim\n"),
        |repo| in_job(repo, "test", " && needs.scope.outputs.test == 'true'", ""),
        |repo| in_job(repo, "test", SAVED_ONCE, "if: \"!cancelled()\"\n        uses: actions/cache/save@"),
        |repo| in_job(repo, "test", SAVED_ONCE, SAVED),
        |repo| in_job(repo, "lint", SAVED, "if: \"!cancelled() && env.CHECK_BASE == ''\"\n        uses: actions/cache/save@"),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace("else before[path][0] for", "else 0 for")),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace("if key[0] not in ours or ", "if ")),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace(" - changed_at(record) < RETIRED", "")),
        |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("export CARGO_PROFILE_TEST_BUILD_OVERRIDE_CODEGEN_UNITS=255\n", "")),
        |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("--doc \"${profile[@]}\"\n", "--doc\n")),
        |repo| repo.edit(AFFECTED, |text| text.replace(" if name not in SLOW", "")),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace(PARALLEL, "{} if shipped else SETTINGS")),
        |repo| repo.edit(PARALLEL_SH, |text| text.replace(" -Zthreads=4", "")),
        |repo| repo.edit(BUILD_CACHE, |text| text.replace(NO_LTO, "\"CARGO_PROFILE_TEST_LTO\": \"thin\"")),
        |repo| repo.edit(AFFECTED, |text| text.replace("{*shared, f\"--package={krate}\", ", "{*shared, \"--workspace\", ")),
        |repo| repo.edit(AFFECTED, |text| text.replace("f\"--bin={name.removeprefix('bin/')}\" if name.startswith(\"bin/\") else ", "")),
        |repo| repo.edit("scripts/ci/test.sh", |text| text.replace("mapfile -t packages < ", "mapfile -t -O 1 packages < ")),
        |repo| repo.edit(AFFECTED, |text| text.replace("binary = runner if listed == whole else listed", "binary = listed")),
        |repo| repo.edit(PARALLEL_SH, |text| text.replace(" --cfg test", "")),
        |repo| repo.edit(PARALLEL_SH, |text| text.replace(" -D warnings", "")),
        |repo| repo.append("crates/sake/src/lib.rs", "#[cfg(not(test))]\nfn unseen() {}\n"),
        |repo| repo.edit("crates/sake/src/lib.rs", |text| text.replace("extern crate sake_unit_macros;", "")),
        |repo| in_job(repo, "windows", UTF8, ""),
        |repo| repo.edit(AFFECTED, |text| text.replace("        \"bench\": matches(", "        \"bench\": bool(proofs) or matches(")),
        |repo| repo.edit(CI, |text| text.replace(SELF_TESTS, "        run: true\n")),
        |repo| repo.edit(CHECK_BASE, |text| text.replace(EVERYTHING, "    *) base=\"HEAD^\" ;;\n")),
        |repo| repo.edit(CHECK_BASE, |text| text.replace(MERGED_ONTO, "    pull_request) base=\"$PR_BASE\" ;;\n")),
        |repo| in_job(repo, "test", "          PUSH_BEFORE: ", "          PR_BASE: ${{ github.event.pull_request.base.sha }}\n          PUSH_BEFORE: "),
        |repo| repo.edit(NIGHTLY, |text| text.replace(MORNING, "    - cron: \"0 18 * * 1-6\"\n")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("    uses: ./.github/workflows/ci.yml\n", "    uses: ./.github/workflows/weekly.yml\n")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("      max-parallel: 4\n", "")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("      max-parallel: 2\n", "")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("    needs: [plan, checks, maps]\n", "    needs: plan\n")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("kani.py map ", "kani.py ")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("        if: \"!cancelled()\"\n        run: tar", "        run: tar")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("    needs: map\n    if: \"!cancelled()\"\n", "    needs: map\n")),
        |repo| repo.edit(NIGHTLY, |text| text.replace("    needs: [checks, map, maps,", "    needs: [map, maps,")),
        |repo| repo.append("crates/sake/src/lib.rs", "#[cfg(windows)]\nfn only_there() {}"),
    ],
};
