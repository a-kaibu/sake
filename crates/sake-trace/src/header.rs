//! 記録の頭: 形式の版と、実行ファイルと、走らせた物の指紋。

use super::*;

/// 記録の形式の版。
pub const FORMAT: &str = "sake-trace 4";

/// 記録した実行の形。再生の前に、いまの実行と同じであることを確かめる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// ランタイムの revision。
    pub runtime: String,
    /// 実行ファイルの SHA-256。
    pub image: [u8; 32],
    /// 実行器の識別 ([`Executor::identity`])。
    pub executor: String,
    /// 命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限 (`Debug` の形)。
    pub limits: String,
    /// 音の出力装置。
    pub speakers: Speakers,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 画面の大きさ。
    pub screen: Screen,
    /// ポップアップメニューを開くか。
    pub popup_menus: PopupMenus,
    /// ゲストから見える OpenGL の版。
    pub opengl: OpenGl,
}

impl Header {
    /// `program` を `executor` で `options` で実行する記録の形。
    ///
    /// # 契約
    /// - 後: ランタイムの revision、イメージの値、実行器の識別、命令の上限、資源の上限、音の装置、コードページ、画面の大きさの記録の形 @test(any_recorded_run_replays_the_same) @test(a_translated_run_replays_only_with_the_same_executor)
    #[must_use]
    pub fn new<L: Leaves + Default>(program: Program<'_>, executor: &impl Executor, options: Options) -> Header {
        Header { runtime: runtime::<L>(), image: image_hash(program), executor: executor.identity(), step_limit: options.step_limit, limits: format!("{:?}", options.limits), speakers: options.speakers, code_page: options.code_page, screen: options.screen, popup_menus: options.popup_menus, opengl: options.opengl }
    }

    /// 記録した設定。kome の資源の上限は既定の値だけを記録から戻せる (それ以外は、再生する側が
    /// 同じ設定を渡し、[`check`] が照合する)。
    ///
    /// # 契約
    /// - 拒む: 記録した資源の上限が既定の値でなければ `ReplayError::Options`
    /// - 後: 記録した設定 (資源の上限は既定の値) @test(any_recorded_run_replays_the_same)
    /// - 失敗: 何も変えない @test(another_image_or_setting_or_runtime_is_refused)
    pub fn options(&self) -> Result<Options, ReplayError> {
        let options = Options { step_limit: self.step_limit, limits: Limits::DEFAULT, speakers: self.speakers, code_page: self.code_page, screen: self.screen, popup_menus: self.popup_menus, opengl: self.opengl };
        if format!("{:?}", options.limits) == self.limits { Ok(options) } else { Err(ReplayError::Options) }
    }
}

/// `L` を組み立てたランタイムの revision: 版、ビルドの識別 (依存の revision も含む)、組み込んだ C のランタイムの DLL の識別。
///
/// # 契約
/// - 後: このランタイムの revision (版、ビルドの識別、組み込んだ C のランタイムの DLL のバイト列の識別 ([`embedded`])) @test(another_image_or_setting_or_runtime_is_refused) @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt) @test(a_trace_of_another_embedded_crt_is_refused)
#[must_use]
pub fn runtime<L: Leaves + Default>() -> String {
    format!("sake {} build {} crt {}", env!("CARGO_PKG_VERSION"), L::default().build(), embedded(&sake_crt::EMBEDDED))
}

/// 組み込む DLL (名前と中身) の識別: 名前の順に、名前、0、長さ (u64 の little endian)、中身の SHA-256。
///
/// # 契約
/// - 後: 名前の順に並べた DLL の名前・長さ・中身の SHA-256 (16 進)。どれか一つのバイトか名前が違えば違う値 @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt)
#[must_use]
pub fn embedded(runtimes: &[(&str, &[u8])]) -> String {
    let mut sorted = runtimes.to_vec();
    sorted.sort();
    let mut hasher = Sha256::new();
    for (name, bytes) in sorted {
        named_bytes(&mut hasher, name, bytes);
    }
    hasher.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text })
}

/// 名前つきのバイト列を、名前、0、長さ (u64 の little endian)、中身の順にハッシュへ足す。
///
/// # 契約
/// - 後: `hasher` に名前・0・長さ・中身を足した @test(the_runtime_identity_changes_with_any_byte_of_the_embedded_crt) @test(another_image_or_setting_or_runtime_is_refused)
#[flux_rs::spec(fn(&mut Sha256, &str, &[u8]))]
fn named_bytes(hasher: &mut Sha256, name: &str, bytes: &[u8]) {
    hasher.update(name.as_bytes());
    hasher.update([0u8]);
    hasher.update(u64::clamped(bytes.len()).to_le_bytes());
    hasher.update(bytes);
}

/// 実行ファイルの SHA-256。
///
/// # 契約
/// - 後: 実行ファイル、名前の順の DLL (名前・長さ・中身)、名前の順の機械のフォント (印・名前・長さ・中身)、既定でない一覧の書体の選び方、既定でない名前と引数、渡された標準入力の SHA-256。DLL もフォントも名前も引数も標準入力も無ければ実行ファイルだけの値 @test(another_image_or_setting_or_runtime_is_refused)
#[must_use]
pub fn image_hash(program: Program<'_>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(program.exe);
    // DLL を伴わない実行の値は、実行ファイルだけの値と同じ。DLL は名前の順に、名前と長さと中身を足す。
    let mut libraries: Vec<_> = program.libraries.iter().map(|library| (library.name.to_ascii_lowercase(), &*library.bytes)).collect();
    libraries.sort();
    for (name, bytes) in libraries {
        named_bytes(&mut hasher, &name, bytes);
    }
    // 機械のフォントを伴わない実行の値は、伴うものが無い値と同じ。フォントは名前の順に、印と名前と長さと中身を足す。
    let mut fonts: Vec<_> = program.fonts.iter().map(|font| (font.name.to_ascii_lowercase(), font.bytes)).collect();
    fonts.sort();
    for (name, bytes) in fonts {
        hasher.update(b"\0font\0");
        named_bytes(&mut hasher, &name, bytes);
    }
    // 受け取ったフォントだけを一覧に出す実行の値は、一覧の選び方を足さない値と同じ。
    match program.font_list {
        sake::run::FontList::Supplied => {}
        sake::run::FontList::Measured => hasher.update(b"\0measured font list\0"),
    }
    // 既定の名前で引数の無い実行の値は、名前と引数を足さない値と同じ。
    if program.name != sake::run::DEFAULT_NAME || !program.arguments.get().is_empty() {
        hasher.update(b"\0name\0");
        hasher.update(program.name.get().as_bytes());
        hasher.update(b"\0arguments\0");
        hasher.update(program.arguments.get().as_bytes());
    }
    // 標準入力を渡されない実行の値は、標準入力を足さない値と同じ。
    match program.stdin {
        sake::run::Stdin::Nul => {}
        sake::run::Stdin::Pipe(bytes) => named_bytes(&mut hasher, "\0stdin", bytes),
        sake::run::Stdin::Fed => named_bytes(&mut hasher, "\0stdin-fed", &[]),
    }
    hasher.finalize().into()
}
