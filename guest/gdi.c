/*
 * GDI と DIB の縦断シナリオ (C2): メモリ DC、DIB セクション (向き、行の幅、32・24・16・8 ビット)、
 * ブラシ、三項の ROP (PatBlt・BitBlt)、点の読み書き、座標の原点、clip、色表、直接の書き込みとの
 * 同期 (GdiFlush)。
 *
 * 画素は DIB セクションのメモリを直に読んで書く (FNV-1a の要約と、決めた位置の生の値)。同じ
 * 実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行の
 * たびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

static DWORD hash(const BYTE *bytes, DWORD len) {
    DWORD value = 2166136261u;
    DWORD i;
    for (i = 0; i < len; i++) {
        value = (value ^ bytes[i]) * 16777619u;
    }
    return value;
}

static void dump(const char *name, const BYTE *bytes, DWORD len) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < len; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 0xFu];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

static BITMAPINFO256 info;

/* `colors` 個の色表 (`table`) を持つ DIB セクション。 */
static HBITMAP dib(LONG width, LONG height, WORD bits, DWORD colors, const RGBQUAD *table, BYTE **out) {
    DWORD i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = colors;
    info.header.clr_important = 0;
    for (i = 0; i < colors; i++) {
        info.colors[i] = table[i];
    }
    *out = NULL;
    return CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)out, NULL, 0);
}

static void object(const char *name, HBITMAP bitmap, const BYTE *bits) {
    BITMAP bm;
    int got = GetObjectA(bitmap, sizeof bm, &bm);
    put(name);
    put(" got=");
    put_hex((DWORD)got);
    put(" type=");
    put_hex((DWORD)bm.type);
    put(" width=");
    put_hex((DWORD)bm.width);
    put(" height=");
    put_hex((DWORD)bm.height);
    put(" width_bytes=");
    put_hex((DWORD)bm.width_bytes);
    put(" planes=");
    put_hex(bm.planes);
    put(" bits_pixel=");
    put_hex(bm.bits_pixel);
    put(" same_bits=");
    put_hex(bm.bits == bits);
    put("\r\n");
}

void entry(void) {
    static const RGBQUAD four[4] = {{0, 0, 0, 0}, {0, 0, 255, 0}, {0, 255, 0, 0}, {30, 20, 10, 0}};
    static const RGBQUAD blue = {255, 0, 0, 0};
    HDC dc, other;
    HBITMAP bitmap, second, old, old_other;
    HBRUSH brush, red;
    HGDIOBJ previous;
    DWORD *pixels, *source;
    BYTE *bits, *bits8, *src8, *bits1, *bits4;
    WORD *words;
    POINT origin;
    RGBQUAD table[4];
    RECT rect;
    int i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdi: start\r\n");

    /* 32 ビット、上から下 (高さが負)。作ったばかりの中身は 0。 */
    dc = CreateCompatibleDC(NULL);
    line("dc.ok", dc != NULL);
    bitmap = dib(8, -6, 32, 0, NULL, &bits);
    line("dib32.ok", bitmap != NULL && bits != NULL);
    pixels = (DWORD *)bits;
    object("dib32", bitmap, bits);
    line("dib32.zero", hash(bits, 8 * 6 * 4));
    old = (HBITMAP)SelectObject(dc, bitmap);
    line("select.old", old != NULL);

    /* ROP: 全てを白、黒、ブラシの色、反転。 */
    line("whiteness", (DWORD)PatBlt(dc, 0, 0, 8, 6, WHITENESS));
    line("whiteness.pixel", pixels[0]);
    line("blackness", (DWORD)PatBlt(dc, 0, 0, 8, 6, BLACKNESS));
    line("blackness.pixel", pixels[47]);
    brush = CreateSolidBrush(RGB(10, 20, 30));
    previous = SelectObject(dc, brush);
    line("brush.previous", previous == GetStockObject(WHITE_BRUSH));
    line("patcopy", (DWORD)PatBlt(dc, 1, 1, 3, 2, PATCOPY));
    line("patcopy.inside", pixels[1 * 8 + 1]);
    line("patcopy.edge", pixels[2 * 8 + 3]);
    line("patcopy.outside", pixels[3 * 8 + 4]);
    line("getpixel.inside", GetPixel(dc, 1, 1));
    line("dstinvert", (DWORD)PatBlt(dc, 2, 0, 1, 6, DSTINVERT));
    line("dstinvert.black", pixels[0 * 8 + 2]);
    line("dstinvert.brush", pixels[1 * 8 + 2]);
    line("patinvert", (DWORD)PatBlt(dc, 0, 1, 8, 1, PATINVERT));
    line("patinvert.brush", pixels[1 * 8 + 1]);
    line("patinvert.inverted", pixels[1 * 8 + 2]);
    line("patinvert.black", pixels[1 * 8 + 7]);
    line("dib32.after_rops", hash(bits, 8 * 6 * 4));

    /* 点: 書いた色を返す。範囲の外は CLR_INVALID (-1)。 */
    line("setpixel", SetPixel(dc, 7, 5, RGB(1, 2, 3)));
    line("setpixel.raw", pixels[47]);
    line("getpixel", GetPixel(dc, 7, 5));
    line("getpixel.outside", GetPixel(dc, 8, 0));
    line("setpixel.outside", SetPixel(dc, 0, 6, RGB(1, 2, 3)));

    /* 直接の書き込み: GdiFlush の後の GDI はメモリの内容を見る。上の 8 ビットも見る。 */
    pixels[0] = 0x00ABCDEFu;
    pixels[3] = 0xFF112233u;
    line("gdiflush", (DWORD)GdiFlush());
    line("direct.getpixel", GetPixel(dc, 0, 0));
    line("direct.alpha.getpixel", GetPixel(dc, 3, 0));
    PatBlt(dc, 3, 0, 1, 1, DSTINVERT);
    line("direct.alpha.inverted", pixels[3]);

    /* 原点: 装置 = 論理 - ウィンドウの原点 + ビューポートの原点。 */
    PatBlt(dc, 0, 0, 8, 6, BLACKNESS);
    origin.x = 77;
    origin.y = 77;
    line("viewport", (DWORD)SetViewportOrgEx(dc, 3, 2, &origin));
    line("viewport.old.x", (DWORD)origin.x);
    line("viewport.old.y", (DWORD)origin.y);
    line("window", (DWORD)SetWindowOrgEx(dc, 1, 1, &origin));
    PatBlt(dc, 0, 0, 2, 2, WHITENESS);
    line("origin.moved", pixels[1 * 8 + 2]);
    line("origin.corner", pixels[2 * 8 + 3]);
    line("origin.unmoved", pixels[0]);
    line("getpixel.logical", GetPixel(dc, 1, 1));
    line("dib32.origin", hash(bits, 8 * 6 * 4));

    /* clip: 論理の座標で与え、呼んだときの原点で装置の座標になる。 */
    line("clip.intersect", (DWORD)IntersectClipRect(dc, 4, 1, 6, 9));
    SetViewportOrgEx(dc, 0, 0, NULL);
    SetWindowOrgEx(dc, 0, 0, NULL);
    PatBlt(dc, 0, 0, 8, 6, WHITENESS);
    line("clip.inside", pixels[2 * 8 + 6]);
    line("clip.outside.left", pixels[2 * 8 + 5]);
    line("clip.outside.top", pixels[1 * 8 + 6]);
    line("dib32.clip", hash(bits, 8 * 6 * 4));
    line("clip.setpixel.outside", SetPixel(dc, 0, 0, RGB(9, 9, 9)));
    line("clip.getpixel.outside", GetPixel(dc, 0, 0));
    line("clip.getpixel.inside", GetPixel(dc, 6, 2));
    line("clip.reset", (DWORD)SelectClipRgn(dc, NULL));
    /* IntersectClipRect の返す値: 内側、重ねて、離れた (空)、面の外へはみ出す、面を覆う。 */
    line("clip.fresh.inside", (DWORD)IntersectClipRect(dc, 1, 1, 3, 3));
    line("clip.again", (DWORD)IntersectClipRect(dc, 2, 2, 4, 4));
    line("clip.apart", (DWORD)IntersectClipRect(dc, 5, 5, 6, 6));
    PatBlt(dc, 0, 0, 8, 6, WHITENESS);
    line("clip.empty.hash", hash(bits, 8 * 6 * 4));
    SelectClipRgn(dc, NULL);
    line("clip.beyond", (DWORD)IntersectClipRect(dc, 4, 1, 6, 9));
    SelectClipRgn(dc, NULL);
    line("clip.cover", (DWORD)IntersectClipRect(dc, -2, -2, 20, 20));
    line("clip.reset.again", (DWORD)SelectClipRgn(dc, NULL));
    PatBlt(dc, 0, 0, 8, 6, BLACKNESS);
    line("dib32.unclipped", hash(bits, 8 * 6 * 4));

    /* BitBlt の ROP: 別の DIB から。 */
    other = CreateCompatibleDC(NULL);
    second = dib(4, 1, 32, 0, NULL, (BYTE **)&source);
    old_other = (HBITMAP)SelectObject(other, second);
    source[0] = 0x00F0F0F0u;
    source[1] = 0x000F0F0Fu;
    source[2] = 0x00FF00FFu;
    source[3] = 0x80123456u;
    for (i = 0; i < 4; i++) {
        pixels[i] = 0x00CC33AAu;
    }
    line("srccopy", (DWORD)BitBlt(dc, 0, 0, 4, 1, other, 0, 0, SRCCOPY));
    dump("srccopy.row", bits, 16);
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, SRCINVERT);
    dump("srcinvert.row", bits, 16);
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, SRCPAINT);
    dump("srcpaint.row", bits, 16);
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, SRCAND);
    dump("srcand.row", bits, 16);
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, NOTSRCCOPY);
    dump("notsrccopy.row", bits, 16);
    /* DSPDxax (0xE2): ブラシ・転送元・転送先の全てを使う。 */
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, 0x00E20746u);
    dump("dspdxax.row", bits, 16);
    /* 同じ DC の中で重なる転送は、転送元を先に全て読んだのと同じ。 */
    for (i = 0; i < 8; i++) {
        pixels[16 + i] = (DWORD)i;
    }
    BitBlt(dc, 1, 2, 6, 1, dc, 0, 2, SRCCOPY);
    dump("overlap.right", bits + 64, 32);
    BitBlt(dc, 0, 2, 6, 1, dc, 2, 2, SRCCOPY);
    dump("overlap.left", bits + 64, 32);
    SelectObject(other, old_other);
    line("delete.second", (DWORD)DeleteObject(second));
    line("delete.dc.first", (DWORD)DeleteDC(other));

    /* FillRect: 選んでいないブラシで塗る。 */
    rect.left = 6;
    rect.top = 4;
    rect.right = 8;
    rect.bottom = 6;
    line("fillrect", (DWORD)FillRect(dc, &rect, (HBRUSH)GetStockObject(WHITE_BRUSH)));
    line("fillrect.pixel", pixels[5 * 8 + 7]);
    line("fillrect.brush.kept", (DWORD)(SelectObject(dc, brush) == brush));

    /* 24 ビット、下から上。行の幅は 4 バイトの境へ揃う (3 画素 9 バイト → 12 バイト)。 */
    second = dib(3, 2, 24, 0, NULL, &bits);
    object("dib24", second, bits);
    SelectObject(dc, second);
    PatBlt(dc, 0, 0, 3, 2, PATCOPY);
    dump("dib24.patcopy", bits, 24);
    SetPixel(dc, 0, 0, RGB(0xAA, 0xBB, 0xCC));
    dump("dib24.setpixel", bits, 24);
    line("dib24.getpixel", GetPixel(dc, 0, 0));

    /* 16 ビット (5-5-5)。色は上の 5 ビットへ切り、読むときは広げる。 */
    SelectObject(dc, bitmap);
    DeleteObject(second);
    second = dib(2, 1, 16, 0, NULL, &bits);
    words = (WORD *)bits;
    SelectObject(dc, second);
    line("dib16.setpixel", SetPixel(dc, 0, 0, RGB(0xFF, 0x80, 0x07)));
    line("dib16.raw", words[0]);
    line("dib16.getpixel", GetPixel(dc, 0, 0));
    PatBlt(dc, 0, 0, 2, 1, PATCOPY);
    line("dib16.brush", words[1]);
    PatBlt(dc, 0, 0, 1, 1, WHITENESS);
    line("dib16.whiteness", words[0]);
    PatBlt(dc, 1, 0, 1, 1, DSTINVERT);
    line("dib16.dstinvert", words[1]);
    line("dib16.getpixel.white", GetPixel(dc, 0, 0));

    /* 8 ビット、4 色の色表。点は最も近い色の番号になり、読むときは色表を引く。 */
    SelectObject(dc, bitmap);
    DeleteObject(second);
    second = dib(4, 2, 8, 4, four, &bits8);
    object("dib8", second, bits8);
    SelectObject(dc, second);
    line("dib8.table", GetDIBColorTable(dc, 0, 4, table));
    line("dib8.table.3", *(DWORD *)&table[3]);
    line("dib8.setpixel.near", SetPixel(dc, 0, 0, RGB(200, 10, 10)));
    line("dib8.setpixel.exact", SetPixel(dc, 1, 0, RGB(10, 20, 30)));
    line("dib8.setpixel.green", SetPixel(dc, 2, 0, RGB(0, 250, 5)));
    dump("dib8.rows", bits8, 8);
    line("dib8.patcopy", (DWORD)PatBlt(dc, 0, 1, 4, 1, PATCOPY));
    dump("dib8.patcopy.rows", bits8, 8);
    line("dib8.recolor", SetDIBColorTable(dc, 1, 1, &blue));
    line("dib8.getpixel.recolored", GetPixel(dc, 0, 0));
    dump("dib8.recolored.rows", bits8, 8);
    red = CreateSolidBrush(RGB(255, 0, 0));
    line("delete.dib32", (DWORD)DeleteObject(bitmap));
    other = CreateCompatibleDC(NULL);
    bitmap = dib(4, 1, 8, 4, four, &src8);
    SelectObject(other, bitmap);
    src8[0] = 1;
    src8[1] = 2;
    src8[2] = 3;
    src8[3] = 0;
    BitBlt(dc, 0, 0, 4, 1, other, 0, 0, SRCINVERT);
    dump("dib8.srcinvert.rows", bits8, 8);
    DeleteObject(red);

    /* 1 ビット、2 色 (黒・白) の色表。画素はバイトの上のビットから詰まる。 */
    {
        static const RGBQUAD mono[2] = {{0, 0, 0, 0}, {255, 255, 255, 0}};
        SelectObject(dc, old);
        DeleteObject(second);
        second = dib(9, 2, 1, 2, mono, &bits1);
        line("dib1.ok", second != NULL && bits1 != NULL);
        object("dib1", second, bits1);
        line("dib1.zero", hash(bits1, 8));
        SelectObject(dc, second);
        line("dib1.setpixel.white0", SetPixel(dc, 0, 0, RGB(255, 255, 255)));
        line("dib1.setpixel.white8", SetPixel(dc, 8, 0, RGB(255, 255, 255)));
        dump("dib1.rows", bits1, 8);
        line("dib1.getpixel.white", GetPixel(dc, 0, 0));
        line("dib1.getpixel.black", GetPixel(dc, 1, 0));
        line("dib1.setpixel.near", SetPixel(dc, 1, 0, RGB(200, 200, 200)));
        line("dib1.setpixel.far", SetPixel(dc, 2, 0, RGB(10, 10, 10)));
        dump("dib1.rows.near", bits1, 8);
        red = CreateSolidBrush(RGB(255, 0, 0));
        previous = SelectObject(dc, red);
        line("dib1.patcopy", (DWORD)PatBlt(dc, 0, 1, 9, 1, PATCOPY));
        dump("dib1.patcopy.rows", bits1, 8);
        line("dib1.getpixel.red", GetPixel(dc, 0, 1));
        SelectObject(dc, previous);
        DeleteObject(red);
        line("dib1.whiteness", (DWORD)PatBlt(dc, 0, 1, 9, 1, WHITENESS));
        dump("dib1.whiteness.rows", bits1, 8);
        line("dib1.dstinvert", (DWORD)PatBlt(dc, 0, 1, 9, 1, DSTINVERT));
        dump("dib1.dstinvert.rows", bits1, 8);
        line("dib1.blackness", (DWORD)PatBlt(dc, 0, 1, 9, 1, BLACKNESS));
        dump("dib1.blackness.rows", bits1, 8);
        line("dib1.table", GetDIBColorTable(dc, 0, 2, table));
    }

    /* 4 ビット、4 色の色表。画素はバイトの上のにぶるから詰まる。 */
    SelectObject(dc, old);
    DeleteObject(second);
    second = dib(5, 1, 4, 4, four, &bits4);
    line("dib4.ok", second != NULL && bits4 != NULL);
    object("dib4", second, bits4);
    line("dib4.zero", hash(bits4, 4));
    SelectObject(dc, second);
    line("dib4.setpixel.0", SetPixel(dc, 0, 0, RGB(10, 20, 30)));
    line("dib4.setpixel.1", SetPixel(dc, 1, 0, RGB(255, 0, 0)));
    line("dib4.setpixel.2", SetPixel(dc, 2, 0, RGB(0, 255, 0)));
    line("dib4.setpixel.3", SetPixel(dc, 3, 0, RGB(0, 0, 0)));
    dump("dib4.rows", bits4, 4);
    line("dib4.getpixel.0", GetPixel(dc, 0, 0));
    line("dib4.getpixel.3", GetPixel(dc, 3, 0));
    line("dib4.whiteness", (DWORD)PatBlt(dc, 0, 0, 5, 1, WHITENESS));
    dump("dib4.whiteness.rows", bits4, 4);
    line("dib4.blackness", (DWORD)PatBlt(dc, 0, 0, 5, 1, BLACKNESS));
    dump("dib4.blackness.rows", bits4, 4);

    /* 16 ビット 565 (BI_BITFIELDS、マスクは見出しに続く 3 DWORD)。 */
    {
        struct {
            BITMAPINFOHEADER header;
            DWORD masks[3];
        } bi565;
        BYTE *bits565;
        WORD *words565;
        HBITMAP bmp565;
        bi565.header.size = sizeof(BITMAPINFOHEADER);
        bi565.header.width = 2;
        bi565.header.height = 1;
        bi565.header.planes = 1;
        bi565.header.bit_count = 16;
        bi565.header.compression = 3; /* BI_BITFIELDS */
        bi565.header.size_image = 0;
        bi565.header.x_per_meter = 0;
        bi565.header.y_per_meter = 0;
        bi565.header.clr_used = 0;
        bi565.header.clr_important = 0;
        bi565.masks[0] = 0xF800;
        bi565.masks[1] = 0x07E0;
        bi565.masks[2] = 0x001F;
        bits565 = NULL;
        bmp565 = CreateDIBSection(NULL, &bi565, DIB_RGB_COLORS, (LPVOID *)&bits565, NULL, 0);
        line("dib565.ok", bmp565 != NULL && bits565 != NULL);
        SelectObject(dc, bmp565);
        words565 = (WORD *)bits565;
        line("dib565.setpixel", SetPixel(dc, 0, 0, RGB(0xFF, 0x80, 0x07)));
        line("dib565.raw", words565[0]);
        line("dib565.getpixel", GetPixel(dc, 0, 0));
        line("dib565.setpixel.green", SetPixel(dc, 1, 0, RGB(0, 0xFF, 0)));
        line("dib565.raw.green", words565[1]);
        line("dib565.getpixel.green", GetPixel(dc, 1, 0));
        line("dib565.getobject", GetObjectA(bmp565, 0, NULL));
        SelectObject(dc, old);
        DeleteObject(bmp565);
    }

    /* 後始末: 消したものは二度消せない。 */
    line("delete.dc.other", (DWORD)DeleteDC(other));
    line("delete.dib8.src", (DWORD)DeleteObject(bitmap));
    SelectObject(dc, old);
    line("delete.dc", (DWORD)DeleteDC(dc));
    line("delete.dib8", (DWORD)DeleteObject(second));
    line("delete.brush", (DWORD)DeleteObject(brush));
    line("delete.again", (DWORD)DeleteObject(brush));
    line("delete.stock", (DWORD)DeleteObject(GetStockObject(BLACK_BRUSH)));

    put("gdi: done\r\n");
    ExitProcess(42);
}
