//! システムのアイコンとカーソルの番号の表と、カーソルの像の形。

use sake_gdi32_core::surface::Depth;
use sake_geom::Point;
use sake_winapi::error::WinError;

use crate::cases::User32Case;
use crate::cursors::calls::SharedHandles;
use crate::cursors::{Cursor, Hcursor, Xor};
use crate::icon::{DibRefusal, Face, MEASURED_SIDE, dib_faces};
use crate::le::word;

/// RT_CURSOR の内容の初めの熱点の大きさ。
const HOTSPOT: usize = 4;
/// 最初の共有のハンドル (奇数で、矢印の後、作ったカーソルの前)。
pub const FIRST_SHARED: u32 = 0x0001_0005;
/// LoadIconA・LoadCursorA(NULL, 番号) の測った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// 番号ごとに別の共有のハンドル (最後のエラーは変えない)。
    Shared,
    /// NULL (最後のエラーは変えない)。
    Null,
    /// NULL とその最後のエラー。
    Missing(WinError),
}

/// アイコンかカーソルか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// LoadIconA・LoadIconW。
    Icon,
    /// LoadCursorA・LoadCursorW。
    Cursor,
}

/// システムのアイコンとカーソルの番号ごとの結果の表。
#[derive(Clone, Copy, Debug)]
pub struct Tables {
    /// アイコン。
    pub icons: &'static [(u32, Loaded)],
    /// カーソル。
    pub cursors: &'static [(u32, Loaded)],
}

impl Tables {
    /// `kind` の表。
    pub(super) const fn of(self, kind: Kind) -> &'static [(u32, Loaded)] {
        match kind {
            Kind::Icon => self.icons,
            Kind::Cursor => self.cursors,
        }
    }

    /// 共有のハンドルの並び (アイコンの表の在る番号、続いてカーソルの表の在る番号)。
    fn shared_entries(self) -> Vec<(Kind, u32)> {
        let mut entries = Vec::new();
        for kind in [Kind::Icon, Kind::Cursor] {
            for (id, loaded) in self.of(kind) {
                if *loaded == Loaded::Shared {
                    entries.push((kind, *id));
                }
            }
        }
        entries
    }

    /// 番号 `id` の共有のハンドル。
    ///
    /// # 契約
    /// - 拒む: 共有のハンドルの無い番号なら `None`
    /// - 後: 並びの位置から決まる奇数のハンドル @test(shared_handles_are_numbered_in_order)
    #[must_use]
    pub fn handle_of(self, kind: Kind, id: u32) -> Option<Hcursor> {
        let mut handle = FIRST_SHARED;
        for entry in self.shared_entries() {
            if entry == (kind, id) {
                return Some(Hcursor(handle));
            }
            handle = handle.saturating_add(2);
        }
        None
    }

    /// LoadIconA(NULL, ..) と LoadCursorA(NULL, ..) の返す共有のハンドルの並び。
    ///
    /// # 契約
    /// - 後: アイコンの並びの後にカーソルの並び @test(shared_handles_are_numbered_in_order)
    #[must_use]
    pub fn shared(self) -> SharedHandles {
        SharedHandles::after(Hcursor(FIRST_SHARED), self.shared_entries().into_iter().map(|(kind, _)| kind == Kind::Cursor))
    }
}

/// カーソルの DIB (BITMAPINFOHEADER・色表・XOR の面・AND の面、下の行から) の形。資源 (RT_CURSOR) と .cur のファイルで同じ。
/// `colored` は白黒の他に受ける深さ。
///
/// # Errors
/// [`dib_faces`] の断る DIB。
///
/// # 契約
/// - 拒む: [`dib_faces`] が `Shape` で断れば `CursorImageForm`、`Short` なら `ShortCursorImage` @test(a_cursor_image_keeps_its_hot_spot)
/// - 後: 熱点 `hot`、大きさ、[`dib_faces`] の面 @test(a_cursor_image_keeps_its_hot_spot) @test(sake::guests cursor8::the_default_host_matches_windows)
pub fn dib_shape(hot: Point<u16>, dib: &[u8], colored: Depth) -> Result<Cursor, User32Case> {
    let faces = dib_faces(dib, colored).map_err(|refusal| match refusal {
        DibRefusal::Shape => User32Case::CursorImageForm,
        DibRefusal::Short => User32Case::ShortCursorImage,
    })?;
    let xor = match faces.xor {
        Face::Mono(plane) => Xor::Mono(plane),
        Face::Color(colors) => Xor::Color(colors),
    };
    Ok(Cursor { hot: Point { x: i32::from(hot.x), y: i32::from(hot.y) }, size: sake_geom::Size { width: MEASURED_SIDE, height: MEASURED_SIDE }, and: faces.and, xor, odd: false })
}

/// RT_CURSOR の内容 (熱点と DIB) からカーソルの形を作る。
pub(super) fn image_shape(image: &[u8]) -> Result<Cursor, User32Case> {
    let dib = image.get(HOTSPOT..).ok_or(User32Case::ShortCursorImage)?;
    dib_shape(Point { x: word(image, 0), y: word(image, 2) }, dib, Depth::Indexed8)
}

