/*
 * システムのフォント (MS ゴシック) の TextOutA の画素: 大きさ・太さ・品質・文字ごとの濃さと、不透明の背景の箱・揃え・
 * 位置の更新・色の混ぜ方・重なる文字を測る。画素は 32 ビットの語ごとの FNV-1a の値で出し、小さな見本だけ全ての画素を出す。
 * CI の Windows には scripts/ci/system-fonts.ps1 が Windows 実機 (808) と同じ msgothic.ttc を入れる。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);
IMPORT BOOL WINAPI GdiFlush(void);

#define SHIFTJIS_CHARSET 0x80
#define TRANSPARENT 1
#define OPAQUE 2
#define TA_UPDATECP 1
#define TA_RIGHT 2
#define TA_CENTER 6
#define TA_BOTTOM 8
#define TA_BASELINE 24

/* 描く先の面: 上から並ぶ 24 か 32 ビットの DIB。 */
typedef struct {
    HDC dc;
    int width;
    int height;
    int bytes;
    int pitch;
    BYTE *bits;
} CANVAS;

static BITMAPINFO256 info;

static CANVAS canvas(int width, int height, int bits) {
    CANVAS c;
    c.width = width;
    c.height = height;
    c.bytes = bits / 8;
    c.pitch = (width * c.bytes + 3) & ~3;
    c.bits = NULL;
    c.dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = BI_RGB;
    SelectObject(c.dc, CreateDIBSection(NULL, &info, 0, (void **)&c.bits, NULL, 0));
    return c;
}

/* 面を 0 か、語ごとに変わる模様 (pattern) で埋める。 */
static void wash(const CANVAS *c, int pattern) {
    DWORD *word = (DWORD *)c->bits;
    DWORD *end = (DWORD *)(c->bits + c->pitch * c->height);
    DWORD value = 0;
    while (word < end) {
        *word++ = value;
        if (pattern) {
            value += 0x0D1F2B35u;
        }
    }
}

/* 面の全ての語の FNV-1a。 */
static DWORD digest(const CANVAS *c) {
    DWORD hash = 0x811C9DC5u;
    const DWORD *word = (const DWORD *)c->bits;
    const DWORD *end = (const DWORD *)(c->bits + c->pitch * c->height);
    GdiFlush();
    while (word < end) {
        hash = (hash ^ *word++) * 0x01000193u;
    }
    return hash;
}

static HGDIOBJ font(const CANVAS *c, int height, int width, int weight, DWORD quality) {
    HGDIOBJ made = CreateFontA(height, width, 0, 0, weight, 0, 0, 0, SHIFTJIS_CHARSET, 0, 0, quality, 1, "MS Gothic");
    SelectObject(c->dc, made);
    return made;
}

static void unfont(const CANVAS *c, HGDIOBJ made) {
    SelectObject(c->dc, GetStockObject(13));
    DeleteObject(made);
}

static void key(const char *name, int height, int weight) {
    put(name);
    put(".");
    put_hex((DWORD)height);
    put(".");
    put_hex((DWORD)weight);
    put("=");
}

static void metrics(const CANVAS *c, int height, int weight) {
    static BYTE tm[56];
    static LONG size[2];
    HGDIOBJ made = font(c, height, 0, weight, 0);
    int i;
    key("tm", height, weight);
    put_hex((DWORD)GetTextMetricsA(c->dc, tm));
    for (i = 0; i < 11; i++) {
        put(" ");
        put_hex((DWORD)((LONG *)tm)[i]);
    }
    for (i = 44; i < 53; i++) {
        put(" ");
        put_hex(tm[i]);
    }
    put(" ");
    put_hex((DWORD)GetTextExtentPoint32A(c->dc, "Ag1", 3, size));
    put(" ");
    put_hex((DWORD)size[0]);
    put(" ");
    put_hex((DWORD)size[1]);
    put("\r\n");
    unfont(c, made);
}

/* 932 の文字の列を一つずつ同じ位置に描いた画素の値を続けて出す。 */
static void letters(const CANVAS *c, const char *text, int count, int height, int weight, DWORD quality) {
    HGDIOBJ made = font(c, height, 0, weight, quality);
    int i;
    key("letters", height, weight);
    SetTextColor(c->dc, RGB(255, 255, 255));
    SetBkMode(c->dc, TRANSPARENT);
    for (i = 0; i < count; i++) {
        wash(c, 0);
        TextOutA(c->dc, 3, 2, text + i * 2, 2);
        put_hex(digest(c));
        put(" ");
    }
    put("\r\n");
    unfont(c, made);
}

/* 932 の一つの列から stride おきに count 個の漢字を、一行に並べて描く。 */
static void kanji(const CANVAS *c, int height, int weight, int stride, int rows) {
    HGDIOBJ made = font(c, height, 0, weight, 0);
    int at = 0;
    int row;
    int i;
    key("kanji", height, weight);
    SetTextColor(c->dc, RGB(255, 255, 255));
    SetBkMode(c->dc, TRANSPARENT);
    for (row = 0; row < rows; row++) {
        char text[16];
        for (i = 0; i < 8; i++) {
            /* 第一水準の 0x889F から 0x9872 の間。 */
            int lead = 0x89 + at / 188 % 15;
            int trail = 0x40 + at % 188;
            text[i * 2] = (char)lead;
            text[i * 2 + 1] = (char)(trail >= 0x7F ? trail + 1 : trail);
            at += stride;
        }
        wash(c, 0);
        TextOutA(c->dc, 1, 1, text, 16);
        put_hex(digest(c));
        put(" ");
    }
    put("\r\n");
    unfont(c, made);
}

static const char MIXED[] = "\x82\xb1\x82\xcc W_g\x81\x5b|";

/* 模様の上に、色と背景と揃えを付けて描く。 */
static void strings(const CANVAS *c, const char *text, int length, int height, int weight, int mode, UINT align, int x, int y) {
    HGDIOBJ made = font(c, height, 0, weight, 0);
    POINT at = {0, 0};
    BOOL drawn;
    key(mode == OPAQUE ? "opaque" : "clear", height, weight);
    wash(c, 1);
    SetTextColor(c->dc, RGB(0x30, 0xC0, 0x10));
    SetBkColor(c->dc, RGB(0xE0, 0x20, 0x90));
    SetBkMode(c->dc, mode);
    SetTextAlign(c->dc, align);
    MoveToEx(c->dc, 9, 5, NULL);
    SetLastError(0x5A);
    drawn = TextOutA(c->dc, x, y, text, length);
    put_hex((DWORD)drawn);
    put(" ");
    put_hex(GetLastError());
    GetCurrentPositionEx(c->dc, &at);
    put(" ");
    put_hex((DWORD)at.x);
    put(" ");
    put_hex((DWORD)at.y);
    put(" ");
    put_hex(digest(c));
    put("\r\n");
    SetTextAlign(c->dc, 0);
    unfont(c, made);
}

/* 同じフォントで続けて描いたときの最後のエラー: 同じ字・別の字・空白・面の外・別のフォントへ替えて戻した後。 */
static void errors(const CANVAS *c) {
    static const char *const TEXTS[] = {"A", "A", "B", " ", " ", "A"};
    HGDIOBJ made = font(c, 24, 0, 400, 0);
    int i;
    put("errors=");
    for (i = 0; i < 6; i++) {
        SetLastError(0x5A);
        TextOutA(c->dc, i == 5 ? 5000 : 1, 1, TEXTS[i], 1);
        put_hex(GetLastError());
        put(" ");
    }
    SelectObject(c->dc, GetStockObject(13));
    SelectObject(c->dc, made);
    SetLastError(0x5A);
    TextOutA(c->dc, 1, 1, "A", 1);
    put_hex(GetLastError());
    put("\r\n");
    unfont(c, made);
}

/* 小さな見本の全ての画素 (一行ごと)。 */
static void picture(const CANVAS *c, const char *text, int height, int weight) {
    static const char DIGITS[] = "0123456789ABCDEF";
    HGDIOBJ made = font(c, height, 0, weight, 0);
    int x;
    int y;
    char pair[3];
    pair[2] = 0;
    key("picture", height, weight);
    put("\r\n");
    wash(c, 0);
    SetTextColor(c->dc, RGB(255, 255, 255));
    SetBkMode(c->dc, TRANSPARENT);
    TextOutA(c->dc, 1, 0, text, 2);
    GdiFlush();
    for (y = 0; y < c->height; y++) {
        for (x = 0; x < c->width * c->bytes; x++) {
            BYTE value = c->bits[y * c->pitch + x];
            pair[0] = DIGITS[value >> 4];
            pair[1] = DIGITS[value & 15];
            put(value == 0 ? "--" : pair);
        }
        put("\r\n");
    }
    unfont(c, made);
}

void entry(void) {
    /* あ 家 ア 襲 漢 と、二つの半角の組。 */
    static const char LETTERS[] = "\x82\xa0\x89\xc6\x83\x41\x8f\x50\x8a\xbf|_g@";
    static const int WEIGHTS[] = {0, 100, 400, 550, 600, 700, 900};
    static const int SIZES[] = {23, 24, 31, 32, 48, 50, 51, 60, 64, 65, 66, 72, 96, 100};
    static const DWORD QUALITIES[] = {1, 2, 5, 6};
    static const UINT ALIGNS[] = {TA_RIGHT, TA_CENTER, TA_BOTTOM, TA_BASELINE, TA_UPDATECP, TA_UPDATECP | TA_RIGHT | TA_BASELINE, TA_UPDATECP | TA_CENTER | TA_BOTTOM};
    static const char TOUCHING[] = "WMQ@#%&_/\\";
    CANVAS small;
    CANVAS middle;
    CANVAS wide;
    CANVAS deep;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("textsys: start\r\n");
    small = canvas(28, 24, 24);
    middle = canvas(112, 104, 24);
    wide = canvas(490, 62, 24);
    deep = canvas(200, 62, 32);
    if (small.bits == NULL || middle.bits == NULL || wide.bits == NULL || deep.bits == NULL) {
        ExitProcess(1);
    }
    for (i = 0; i < 7; i++) {
        metrics(&small, 40, WEIGHTS[i]);
        letters(&middle, LETTERS, 2, 40, WEIGHTS[i], 0);
    }
    metrics(&small, 60, 700);
    metrics(&small, -24, 700);
    metrics(&small, 32, 400);
    metrics(&small, 96, 700);
    metrics(&small, 12, 700);
    metrics(&small, 150, 700);
    for (i = 0; i < 14; i++) {
        letters(&middle, LETTERS, 7, SIZES[i], 400, 0);
        letters(&middle, LETTERS, 7, SIZES[i], 700, 0);
    }
    for (i = 0; i < 4; i++) {
        letters(&middle, LETTERS, 1, 40, 700, QUALITIES[i]);
    }
    kanji(&wide, 60, 700, 41, 8);
    kanji(&wide, 60, 400, 83, 4);
    kanji(&wide, 24, 700, 83, 4);
    kanji(&wide, 24, 400, 83, 4);
    strings(&deep, MIXED, 11, 24, 400, OPAQUE, 0, 16, 4);
    strings(&deep, MIXED, 11, 24, 700, OPAQUE, 0, 16, 4);
    strings(&deep, MIXED, 11, 24, 400, TRANSPARENT, 0, 16, 4);
    strings(&deep, MIXED, 11, 24, 700, TRANSPARENT, 0, 16, 4);
    strings(&wide, MIXED, 11, 60, 400, OPAQUE, 0, 16, 1);
    strings(&wide, MIXED, 11, 60, 700, OPAQUE, 0, 16, 1);
    strings(&wide, MIXED, 11, 60, 700, TRANSPARENT, 0, -20, -9);
    strings(&wide, "____", 4, 60, 700, TRANSPARENT, 0, 5, 1);
    strings(&wide, "____", 4, 60, 400, TRANSPARENT, 0, 5, 1);
    /* 隣の字の縁が重なる記号と、同じ字の重なり。 */
    strings(&wide, TOUCHING, 10, 60, 700, TRANSPARENT, 0, 5, 1);
    strings(&wide, TOUCHING, 10, 60, 400, TRANSPARENT, 0, 5, 1);
    strings(&wide, TOUCHING, 10, 32, 700, TRANSPARENT, 0, 5, 1);
    strings(&wide, TOUCHING, 10, 23, 400, OPAQUE, 0, 5, 1);
    strings(&wide, "\x81\x5b\x84\xb0\x84\xaa\x81\x5b", 8, 60, 700, OPAQUE, 0, 5, 1);
    strings(&wide, "\x81\x5b\x84\xb0\x84\xaa\x81\x5b", 8, 24, 400, TRANSPARENT, 0, 5, 1);
    strings(&wide, "", 0, 24, 700, OPAQUE, 0, 5, 1);
    strings(&deep, " ", 1, 24, 700, OPAQUE, 0, 5, 1);
    strings(&deep, "|", 1, 32, 400, OPAQUE, 0, 5, 1);
    for (i = 0; i < 7; i++) {
        strings(&deep, MIXED, 4, 24, 700, OPAQUE, ALIGNS[i], 90, 30);
    }
    errors(&small);
    picture(&small, "\x82\xa0", 23, 400);
    picture(&small, "\x82\xa0", 24, 700);
    ExitProcess(42);
}
