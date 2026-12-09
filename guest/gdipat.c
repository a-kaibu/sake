/*
 * GDI のビットマップのブラシ (CreateDIBPatternBrushPt) の縦断シナリオ:
 * 8x8 の並び・ブラシの原点・色の変換・作ったときの複写・正しくない引数の応答を書く。
 *
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT HBRUSH WINAPI CreateDIBPatternBrushPt(const void *bits, UINT usage);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);

static void copy(BYTE *to, const BYTE *from, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        to[i] = from[i];
    }
}

static BITMAPINFO256 info;

/* 32 ビットの DIB セクション。 */
static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

static void put2(DWORD v) {
    put_hex(v);
    put(" ");
}

void entry(void) {
    HDC targetdc;
    HBITMAP target;
    BYTE *targetbits = NULL;
    HDC patdc;
    HBITMAP pat;
    BYTE *patbits = NULL;
    DWORD *pp;
    DWORD *tp;
    BITMAPINFO256 bh;
    HBRUSH brush;
    HGDIOBJ old;
    LONG x;
    LONG y;
    DWORD v;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdipat: start\r\n");
    target = dib32(16, 16, &targetbits);
    targetdc = CreateCompatibleDC(NULL);
    SelectObject(targetdc, target);
    pat = dib32(8, 8, &patbits);
    patdc = CreateCompatibleDC(NULL);
    SelectObject(patdc, pat);
    line("setup", target != NULL && pat != NULL && targetdc != NULL);
    if (targetbits == NULL || patbits == NULL) {
        ExitProcess(42);
    }
    /* 模様のビットマップ: 位置を符号化する色で埋める。行 r 列 c は R=r*32, G=c*32, B=0。 */
    pp = (DWORD *)patbits;
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8; x++) {
            /* DIB は下から上: メモリの行 y は見た目の下から y 行目。 */
            pp[y * 8 + x] = (DWORD)((y * 32) << 16 | (x * 32) << 8);
        }
    }
    /* CreateDIBPatternBrushPt に渡す BITMAPINFO + 画素。 */
    bh = info;
    brush = CreateDIBPatternBrushPt(&bh, 0);
    line("brush.nullbits", brush == NULL);
    /* 画素を BITMAPINFO の後ろに置いた形で渡す: 実際は bits を指すメモリにヘッダごと渡す。
       CreateDIBPatternBrushPt は BITMAPINFO (ヘッダ + 色表) と画素データの連なりを指す。 */
    {
        static BYTE packed[sizeof(BITMAPINFOHEADER) + 8 * 8 * 4];
        DWORD *pix = (DWORD *)(packed + sizeof(BITMAPINFOHEADER));
        copy(packed, (const BYTE *)&info.header, sizeof(BITMAPINFOHEADER));
        copy((BYTE *)pix, patbits, 8 * 8 * 4);
        brush = CreateDIBPatternBrushPt(packed, 0);
        line("brush", brush != NULL);
    }
    if (brush == NULL) {
        put("gdipat: end\r\n");
        ExitProcess(42);
    }
    /* 模様のビットマップを消してもブラシは残るか (複写の確認)。 */
    line("deletedc", (DWORD)DeleteDC(patdc));
    line("deletepat", (DWORD)DeleteObject(pat));
    /* 16x16 を塗って並びを読む。読むのはメモリそのままの行順 (下から上)。 */
    tp = (DWORD *)targetbits;
    for (y = 0; y < 16 * 16; y++) {
        tp[y] = 0;
    }
    old = SelectObject(targetdc, brush);
    PatBlt(targetdc, 0, 0, 16, 16, PATCOPY);
    GdiFlush();
    SelectObject(targetdc, old);
    /* 画素の色を G,R の組で書く: 値は (行, 列) を示す。 */
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            v = tp[y * 16 + x];
            put2((v >> 8) & 0xFFFFu);
        }
        put("\r\n");
    }
    /* control a: paint again without touching the origin. */
    for (y = 0; y < 16 * 16; y++) {
        tp[y] = 0;
    }
    old = SelectObject(targetdc, brush);
    line("ctrl.noreset", (DWORD)PatBlt(targetdc, 0, 0, 8, 8, PATCOPY));
    GdiFlush();
    SelectObject(targetdc, old);
    put("ctrla.row0 ");
    for (x = 0; x < 8; x++) {
        put2((tp[15 * 16 + x] >> 8) & 0xFFFFu);
    }
    put("\r\n");
    /* control b: set origin (0, 0) then paint. */
    line("setorg", (DWORD)SetBrushOrgEx(targetdc, 0, 0, NULL));
    for (y = 0; y < 16 * 16; y++) {
        tp[y] = 0;
    }
    old = SelectObject(targetdc, brush);
    line("ctrl.org00", (DWORD)PatBlt(targetdc, 0, 0, 8, 8, PATCOPY));
    GdiFlush();
    SelectObject(targetdc, old);
    put("ctrlb.row0 ");
    for (x = 0; x < 8; x++) {
        put2((tp[15 * 16 + x] >> 8) & 0xFFFFu);
    }
    put("\r\n");
    /* ブラシの原点 (2, 3)。 */
    line("patblt.origin23", 0);
    SetBrushOrgEx(targetdc, 2, 3, NULL);
    for (y = 0; y < 16 * 16; y++) {
        tp[y] = 0;
    }
    old = SelectObject(targetdc, brush);
    PatBlt(targetdc, 0, 0, 8, 8, PATCOPY);
    GdiFlush();
    SelectObject(targetdc, old);
    put("origin\r\n");
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8; x++) {
            v = tp[(15 - y) * 16 + x];
            put2((v >> 8) & 0xFFFFu);
        }
        put("\r\n");
    }
    DeleteObject(brush);
    /* NULL と正しくない引数。 */
    brush = CreateDIBPatternBrushPt(NULL, 0);
    line("null", brush == NULL);
    put("gdipat: end\r\n");
    ExitProcess(42);
}
