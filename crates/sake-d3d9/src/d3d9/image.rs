//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC)、置き場所、Lock と GetDC。

use sake_d3d9_core::d3d9::sizes::Array;
use sake_save::Save;
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::{A1R5G5B5, A8R8G8B8, R5G6B5, X1R5G5B5, X8R8G8B8, lock_part};
use super::texture::Place;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use sake_gdi32::surface::{Depth, Layout};
use sake_gdi32::{Dib, Lent};
use sake_raster::fixed3d::Format;
use sake_raster::geom::{Rect, Size};
use sake_raster::drawing::Drawing;
use sake::win::state;
pub(super) use sake_d3d9_core::d3d9::surface::Shape;

/// D3DPOOL_DEFAULT。
pub(super) const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub(super) const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub(super) const POOL_SYSTEMMEM: u32 = 2;
/// D3DPOOL_SCRATCH。
pub(super) const POOL_SCRATCH: u32 = 3;

/// D3DLOCK_READONLY。
pub(super) const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_DISCARD。
const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
pub(super) const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;

/// 画素の置き場所。
#[derive(Debug, Save)]
pub(super) enum Pixels {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    #[save(1)]
    Guest(#[save(1)] Va),
    /// CPU が Lock できない色の面。描く命令は、画素を読むまで溜める。
    #[save(2)]
    Host(#[save(1)] Drawing),
    /// 深度の面 (値を読む方法は無い) の標本の数と質。
    #[save(3)]
    Depth(#[save(1)] [u32; 2]),
}

impl Pixels {
    /// ホストに置いた色の面。
    ///
    /// # 契約
    /// - 拒む: ホストに置いた色の面でなければ `None`
    /// - 後: 面の画素と溜めた命令 @test(sake::guests d3d9init::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 面の大きさは形で決まる
    #[flux_rs::spec(fn(&mut Self) -> Option<&mut Drawing>)]
    pub(super) const fn host_mut(&mut self) -> Option<&mut Drawing> {
        match self {
            Pixels::Host(drawing) => Some(drawing),
            Pixels::Guest(_) | Pixels::Depth(_) => None,
        }
    }
}

/// 面の画素の並びの、ゲストのメモリでの大きさと 32 ビットの色への直し。
pub(super) trait Extent: Sized {
    /// 幅 `width` 画素の一行の塊のバイト数 (詰め物の無い長さ)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 塊の数と塊のバイト数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ拒む)
    fn line(self, width: u32) -> Result<u32, End>;

    /// 画素の行の幅 (バイト)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: [`Self::line`] を 4 の倍数に切り上げた値 @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ拒む)
    fn pitch(self) -> Result<u32, End>;

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 行の幅と塊の行の数の積 @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    fn bytes(self) -> Result<u32, End>;

    /// [`Shape::converted`] の形式の画素 `raw` の矩形 `part` を、幅が面と同じ 32 ビットの画素 `into` の同じ所に書く。
    ///
    /// # 契約
    /// - 拒む: 行の幅が収まらなければ `End`
    /// - 後: [`Shape::unpack_part`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 変える: into
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 矩形はどの値でも (収まらない画素は書かない)
    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End>;

    /// 画素 `raw` の全てを 32 ビットの色にしたもの。32 ビットの色の形式はそのまま。
    ///
    /// # 契約
    /// - 拒む: 大きさが収まらなければ `End`
    /// - 後: [`Shape::expanded`] の画素 @test(sake::guests d3d9format::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 画素はどの値でも (読むだけ)
    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End>;
}

impl Extent for Shape {
    fn line(self, width: u32) -> Result<u32, End> {
        self.line_bytes(width).ok_or(state("面の行の幅"))
    }

    fn pitch(self) -> Result<u32, End> {
        self.row_bytes().ok_or(state("面の行の幅"))
    }

    fn bytes(self) -> Result<u32, End> {
        self.total_bytes().ok_or(state("面のバイト数"))
    }

    fn unpack(self, format: Format, raw: &[u8], part: Rect<u32>, into: &mut [u8]) -> Result<(), End> {
        self.unpack_part(format, raw, part, into).ok_or(state("面の行の幅"))
    }

    fn unpacked(self, raw: Rc<Vec<u8>>) -> Result<Rc<Vec<u8>>, End> {
        self.expanded(raw).ok_or(state("面のバイト数"))
    }
}

/// 面かテクスチャの一つの段。
#[derive(Debug, Save)]
pub(super) struct Image {
    /// 形。
    #[save(1)]
    pub(super) shape: Shape,
    /// 画素。
    #[save(2)]
    pub(super) pixels: Pixels,
    /// Lock か GetDC で貸しているか。
    #[save(3)]
    hold: Hold,
    /// 描く命令に最後に渡した、ゲストのメモリの画素の写し。
    #[save(4)]
    pub(super) sent: Option<Rc<Vec<u8>>>,
    /// CPU が Lock できる描く先の面として作ったか (CreateRenderTarget の引数)。
    #[save(5)]
    pub(super) lockable: bool,
}

/// 面の画素を CPU に貸している形。一度に一つだけ。
#[derive(Debug, Default, Save)]
enum Hold {
    /// 貸していない。
    #[default]
    #[save(1)]
    Free,
    /// Lock している。
    #[save(2)]
    Locked,
    /// GetDC で DC を貸している。
    #[save(3)]
    Dc(#[save(1)] Lent),
}

impl Image {
    /// 画素 `pixels` を持つ、貸していない面。
    pub(super) const fn new(shape: Shape, pixels: Pixels) -> Self {
        Image { shape, pixels, hold: Hold::Free, sent: None, lockable: false }
    }

    /// D3DSURFACE_DESC の八語。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの標本の数と質、他は 0 の [`Shape::desc`] @test(sake::guests d3d9chain::the_default_host_matches_windows)
    pub(super) const fn desc(&self) -> [u32; 8] {
        self.shape.desc(self.samples())
    }

    /// 標本の数と質。
    ///
    /// # 契約
    /// - 後: 深度の面なら作ったときの組、他は 0 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    const fn samples(&self) -> [u32; 2] {
        match self.pixels {
            Pixels::Depth(samples) => samples,
            Pixels::Guest(_) | Pixels::Host(_) => [0, 0],
        }
    }

    /// 深度の面が、大きさ `target` の標本を重ねない描く先を覆うか。
    ///
    /// # 契約
    /// - 後: 標本を重ねず、幅も高さも `target` 以上なら真 @test(sake::guests d3d9chain::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    pub(super) const fn covers(&self, target: Shape) -> bool {
        let [count, _] = self.samples();
        count == 0 && self.shape.width >= target.width && self.shape.height >= target.height
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    pub(super) fn hosted(shape: Shape) -> Result<Self, End> {
        let (Ok(width), Ok(height)) = (u16::try_from(shape.width), u16::try_from(shape.height)) else {
            return Err(state("CPU が Lock できない面の大きさ"));
        };
        let mut drawing = Drawing::new(Size { width, height }, shape.has_alpha());
        if let Some(format) = shape.converted() {
            // 0 の画素の塊も、色にすると 0 とは限らない (アルファの無い形式と DXT1 は不透明の黒)。
            let zeros = vec![0; host_len(shape.bytes()?)];
            drawing.write(|pixels| shape.unpack(format, &zeros, shape.bounds(), pixels))?;
        }
        Ok(Image::new(shape, Pixels::Host(drawing)))
    }

    /// 単独の面が持つゲストのメモリの領域の先頭。
    pub(super) const fn memory(&self) -> Option<Va> {
        match self.pixels {
            Pixels::Guest(base) => Some(base),
            Pixels::Host(_) | Pixels::Depth(_) => None,
        }
    }

    /// GetDC で DC を貸しているか。
    ///
    /// # 契約
    /// - 後: DC を貸していれば真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(super) const fn drawn_on(&self) -> bool {
        matches!(self.hold, Hold::Dc(_))
    }

    /// 立体の段に Lock の印を付ける。
    ///
    /// # 契約
    /// - 前: 貸していない @caller
    /// - 後: Lock している @test(sake::guests d3d9volume::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) const fn hold_locked(&mut self) {
        self.hold = Hold::Locked;
    }

    /// Lock を解く。
    ///
    /// # 契約
    /// - 後: Lock していれば解いて真、他は何も変えず偽 @test(sake::guests d3d9volume::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) const fn release_lock(&mut self) -> bool {
        let locked = matches!(self.hold, Hold::Locked);
        if locked {
            self.hold = Hold::Free;
        }
        locked
    }

    /// Lock も GetDC もしていないか。
    ///
    /// # 契約
    /// - 後: 画素を貸していなければ真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(super) const fn idle(&self) -> bool {
        matches!(self.hold, Hold::Free)
    }
}

/// Lock の旗を、測った組か確かめる。
pub(super) fn known_lock(api: &'static str, flags: u32) -> Result<(), End> {
    let plain = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0;
    if plain || flags == LOCK_DISCARD { Ok(()) } else { Err(unsupported(api, D3d9Case::LockFlags)) }
}

/// 面を Lock し、D3DLOCKED_RECT (行の幅と左上の画素の番地) を `out` に書く。
///
/// 実機 (guest/d3d9init.golden、guest/d3d9tex.golden): Lock か GetDC をした面をもう一度 Lock すると D3DERR_INVALIDCALL で何も
/// 書かず、Lock できない面は D3DERR_INVALIDCALL で 0 を二つ書く。書くための Lock は、テクスチャの一番大きい段の矩形を汚す。
///
/// # 契約
/// - 拒む: 面でない、Lock できる描く先の面、測っていない旗、左上が面の外の矩形、読めない矩形なら `End`
/// - 後: 書けない出力先ならアクセス違反の例外で、面は変わらない。D3D_OK なら面は Lock され、`out` は行の幅と `rect` の左上の画素の番地。READONLY も NO_DIRTY_UPDATE も無ければその矩形が汚れる。INVALIDCALL なら面は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `out` に書く途中で止まる
/// - 順序: `out` に書いてから Lock した印を付ける
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Spot, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn lock_image(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, spot: Spot, out: u32, rect: u32, flags: u32) -> Result<Reply, End> {
    let image = spot.image(ctx.dll(), api)?;
    if !image.idle() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(base) = image.memory() else {
        if image.lockable {
            return Err(unsupported(api, D3d9Case::LockTarget));
        }
        return Ok(Reply::after(put_or_raise(ctx, out, &[0, 0])?, Reply::Return(INVALIDCALL)));
    };
    known_lock(api, flags)?;
    let (shape, pitch) = (image.shape, image.shape.pitch()?);
    let (corner, part) = if rect == 0 {
        (0, shape.bounds())
    } else {
        let part: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        let inside = lock_part(&part, shape.width, shape.height).ok_or(unsupported(api, D3d9Case::LockOutside))?;
        (shape.offset(inside, pitch).ok_or(state("Lock の左上の画素の位置"))?, inside)
    };
    let bits = Array { base: base.get(), stride: 1 }.at(corner).ok_or(state("Lock の左上の画素の番地"))?;
    if let Err(raised) = put_or_raise(ctx, out, &[pitch, bits])? {
        return Ok(raised);
    }
    spot.image_mut(ctx.dll_mut(), api)?.hold = Hold::Locked;
    if flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) == 0 {
        spot.soil(ctx.dll_mut(), api, part)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 面の Lock を解く。Lock していなくても D3D_OK。貸した DC は変わらない。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, Spot) -> Result<u32, End>)]
pub(super) fn unlock_image(d3d: &mut D3d9, api: &'static str, spot: Spot) -> Result<u32, End> {
    let image = spot.image_mut(d3d, api)?;
    if matches!(image.hold, Hold::Locked) {
        image.hold = Hold::Free;
    }
    Ok(D3D_OK)
}

/// 面 `this` の画素を描く先にする DC を作り、ハンドルを `out` に書く。
///
/// 実機 (guest/d3d9tex.golden): Lock か GetDC をしている面と Lock できない面は D3DERR_INVALIDCALL で何も書かない。最後の
/// エラーは変わらない。テクスチャの面なら全体が汚れる。GDI の描いた画素の 4 バイト目は 0 になる。
///
/// # 契約
/// - 拒む: 面でない、Lock できる描く先の面、書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: D3D_OK なら面は DC を貸し、`out` はそのハンドル。INVALIDCALL なら何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn lend_dc(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, out: u32) -> Result<u32, End> {
    let image = ctx.dll().image(api, this)?;
    if image.lockable {
        return Err(unsupported(api, D3d9Case::LockTarget));
    }
    let (Some(bits), true) = (image.memory(), image.idle()) else {
        return Ok(INVALIDCALL);
    };
    let shape = image.shape;
    // 16 ビットの色は R5G6B5・X1R5G5B5・A1R5G5B5 だけが DC を貸す (guest/d3d9format.golden)。
    let depth = match shape.format {
        R5G6B5 => Depth::Rgb565,
        X1R5G5B5 | A1R5G5B5 => Depth::Rgb555,
        _ if shape.converted().is_some() => return Ok(INVALIDCALL),
        _ => Depth::Rgb32,
    };
    let layout = Layout::borrowed(Size { width: shape.width, height: shape.height }, depth, shape.pitch()?).ok_or(state("面の DC の並び"))?;
    let lent = super::needs::surface_dc(ctx, Dib { bits, mapped: shape.bytes()?, layout, palette: Vec::new() })?;
    let handle = lent.handle();
    ctx.dll_mut().image_mut(api, this)?.hold = Hold::Dc(lent);
    Spot::Surface(this).soil(ctx.dll_mut(), api, shape.bounds())?;
    put_words(ctx, api, out, &[handle])?;
    Ok(D3D_OK)
}

/// 面 `this` の貸した DC `hdc` を返す。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: `hdc` が貸している DC なら消えて D3D_OK、他は INVALIDCALL で何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn return_dc(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, hdc: u32) -> Result<u32, End> {
    let hold = &mut ctx.dll_mut().image_mut(api, this)?.hold;
    if !matches!(hold, Hold::Dc(lent) if lent.handle() == hdc) {
        return Ok(INVALIDCALL);
    }
    if let Hold::Dc(lent) = std::mem::take(hold) {
        super::needs::drop_surface_dc(ctx, &lent);
    }
    Ok(D3D_OK)
}

/// Lock する・写す相手。
#[derive(Clone, Copy, Debug)]
pub(super) enum Spot {
    /// 面のオブジェクト。
    Surface(u32),
    /// テクスチャのオブジェクトと、在ることを確かめた段の場所。
    Level(u32, Place),
}

impl Spot {
    /// 相手の中身。
    pub(super) fn image<'a>(self, d3d: &'a D3d9, api: &'static str) -> Result<&'a Image, End> {
        match self {
            Spot::Surface(this) => d3d.image(api, this),
            Spot::Level(this, place) => d3d.texture(api, this)?.image(place).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }

    /// [`Spot::image`] の書き換えられる形。
    pub(super) fn image_mut<'a>(self, d3d: &'a mut D3d9, api: &'static str) -> Result<&'a mut Image, End> {
        match self {
            Spot::Surface(this) => d3d.image_mut(api, this),
            Spot::Level(this, place) => d3d.texture_mut(api, this)?.image_mut(place).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }

    /// 相手がテクスチャの一番大きい段なら、矩形 `part` を汚す (IDirect3DDevice9::UpdateTexture が写す所)。
    ///
    /// # 契約
    /// - 拒む: 面かテクスチャでなければ `End`
    /// - 後: テクスチャの一番大きい段なら `part` が汚れ、他は何も変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows)
    /// - 変える: d3d
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 座標はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self, &mut D3d9, &str, Rect<u32>) -> Result<(), End>)]
    fn soil(self, d3d: &mut D3d9, api: &'static str, part: Rect<u32>) -> Result<(), End> {
        let texture = match self {
            Spot::Level(this, Place { face, level: 0 }) => Some((this, face)),
            Spot::Level(_, _) => None,
            Spot::Surface(this) => d3d.largest_level(api, this)?,
        };
        if let Some((texture, face)) = texture {
            d3d.texture_mut(api, texture)?.soil(face, part).ok_or(state("段の無いテクスチャ"))?;
        }
        Ok(())
    }
}

/// 語 `words` を番地 `out` に小さい端で書く。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn put_words(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, D3d9Case::UnwritableOut)
}

/// 語 `words` を番地 `out` に小さい端で書く。書けなければ、実機と同じアクセス違反の例外にする。
///
/// # 契約
/// - 拒む: ホストが止めれば `End`
/// - 後: `out` からの全ての語。書けない番地なら呼び出したスレッドの例外の答え @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, &[u32]) -> Result<Result<(), Reply>, End>)]
pub(super) fn put_or_raise(ctx: &mut Ctx<'_, '_, D3d9>, out: u32, words: &[u32]) -> Result<Result<(), Reply>, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let at = ctx.at();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_raise(at)
}

/// 番地 `from` の `N` 語。読めなければ、実機と同じアクセス違反の例外にする。
///
/// # 契約
/// - 拒む: ホストが止めれば `End`
/// - 後: `from` からの `N` 語。読めない番地なら呼び出したスレッドの例外の答え @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32) -> Result<Result<[u32; N], Reply>, End>)]
pub(super) fn get_or_raise<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, from: u32) -> Result<Result<[u32; N], Reply>, End> {
    let at = ctx.at();
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_raise(at)
}

/// 番地 `from` の `N` 語。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn get_words<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, from: u32) -> Result<[u32; N], End> {
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_unsupported(api, D3d9Case::UnreadableArgs)
}

/// 描く先 `target` の画素を SYSTEMMEM の面 `memory` に写す (GetRenderTargetData)。
///
/// # 契約
/// - 拒む: 面でない、形式と大きさの同じ X8R8G8B8 か A8R8G8B8 の Lock できない面から Lock していない SYSTEMMEM の面への写しでない、または書けなければ `End`
/// - 後: `memory` の画素は `target` の画素 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn copy_to_memory(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, target: u32, memory: u32) -> Result<(), End> {
    let into = ctx.dll().image(api, memory)?;
    let (shape, base, idle) = (into.shape, into.memory(), into.idle());
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let from = d3d.image_mut(api, target)?;
    let alike = matches!(shape.format, X8R8G8B8 | A8R8G8B8) && from.shape == Shape { usage: from.shape.usage, pool: POOL_DEFAULT, ..shape } && shape.pool == POOL_SYSTEMMEM;
    let (Pixels::Host(drawing), Some(base), true, true) = (&mut from.pixels, base, alike, idle) else {
        return Err(unsupported(api, D3d9Case::CopyShape));
    };
    abi::write_bytes(process, env, base, &drawing.pixels()).or_unsupported(api, D3d9Case::UnwritableOut)
}
