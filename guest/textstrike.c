/*
 * 埋め込みのビットマップを使う大きさ (em が 7 から 22 画素) の、システムのフォント (MS ゴシック・MS UI Gothic) の文字の幅と画素。
 * 体験版 4907 の起動メニューは MS UI Gothic の 11 画素で描く。品質 0 (既定) と 3 (なめらかにしない) の両方で測り、画素は 32 ビット
 * の語ごとの FNV-1a の値で出し、小さな見本だけ全ての画素を出す。品質の他の値 (体験版 2037 の設定の窓は 4、なめらかにする) は、
 * 大きさごとに文字列の幅と画素を合わせた値だけを、0 と 3 と並べて出す。4 の 21 画素から (面の gasp が灰色を許す大きさ) はビットマップを
 * 使わないので出さない。
 */
#include "out.h"
#include "gdi.h"
#include "canvas.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

#define SHIFTJIS_CHARSET 0x80
#define TRANSPARENT 1
#define OPAQUE 2

static const char *const FACES[] = {"MS UI Gothic", "MS Gothic"};
static const DWORD QUALITIES[] = {0, 3};

static HGDIOBJ weighted(const CANVAS *c, int face, int ppem, int weight, DWORD quality) {
    HGDIOBJ made = CreateFontA(-ppem, 0, 0, 0, weight, 0, 0, 0, SHIFTJIS_CHARSET, 0, 0, quality, 1, FACES[face]);
    SelectObject(c->dc, made);
    return made;
}

static HGDIOBJ font(const CANVAS *c, int face, int ppem, DWORD quality) {
    return weighted(c, face, ppem, 400, quality);
}

static void unfont(const CANVAS *c, HGDIOBJ made) {
    SelectObject(c->dc, GetStockObject(13));
    DeleteObject(made);
}

static void key(const char *name, int face, int ppem, DWORD quality) {
    put(name);
    put(".");
    put_hex((DWORD)face);
    put(".");
    put_hex((DWORD)ppem);
    put(".");
    put_hex(quality);
    put("=");
}

static LONG wide(const CANVAS *c, const char *text, int length) {
    static LONG size[2];
    GetTextExtentPoint32A(c->dc, text, length, size);
    return size[0];
}

/* 印字できる ASCII の文字を一つずつ測った幅。 */
static void widths(const CANVAS *c, int face, int ppem, DWORD quality) {
    HGDIOBJ made = font(c, face, ppem, quality);
    char text[1];
    key("widths", face, ppem, quality);
    for (text[0] = 0x20; text[0] < 0x7F; text[0]++) {
        put_hex((DWORD)wide(c, text, 1));
        put(" ");
    }
    put("\r\n");
    unfont(c, made);
}

/* 模様の上に、背景を塗る描き方と塗らない描き方で描いた文字列の、幅と画素の値。 */
static void strings(const CANVAS *c, const char *text, int length, int face, int ppem, DWORD quality) {
    HGDIOBJ made = font(c, face, ppem, quality);
    key("text", face, ppem, quality);
    put_hex((DWORD)wide(c, text, length));
    SetTextColor(c->dc, RGB(0x30, 0xC0, 0x10));
    SetBkColor(c->dc, RGB(0xE0, 0x20, 0x90));
    SetBkMode(c->dc, OPAQUE);
    wash(c, 1);
    TextOutA(c->dc, 5, 3, text, length);
    put(" ");
    put_hex(digest(c));
    SetBkMode(c->dc, TRANSPARENT);
    wash(c, 1);
    TextOutA(c->dc, 5, 3, text, length);
    put(" ");
    put_hex(digest(c));
    put("\r\n");
    unfont(c, made);
}

/* 模様の上に背景を塗って描いた文字列の、幅と画素の値を合わせた値。 */
static DWORD drawn(const CANVAS *c, const char *text, int length, int face, int ppem, DWORD quality) {
    HGDIOBJ made = font(c, face, ppem, quality);
    DWORD width = (DWORD)wide(c, text, length);
    SetBkMode(c->dc, OPAQUE);
    wash(c, 1);
    TextOutA(c->dc, 5, 3, text, length);
    unfont(c, made);
    return digest(c) ^ width;
}

/* 大きさ (ビットマップの無い 23 画素からも) ごとの、全角の文字の幅。 */
static void doubles(const CANVAS *c, int face, int weight) {
    int ppem;
    put("doubles.");
    put_hex((DWORD)face);
    put(".");
    put_hex((DWORD)weight);
    put("=");
    for (ppem = 10; ppem < 48; ppem++) {
        HGDIOBJ made = weighted(c, face, ppem, weight, 0);
        put_hex((DWORD)wide(c, "\x8b\x4e", 2));
        put(" ");
        unfont(c, made);
    }
    put("\r\n");
}

/* 小さな見本の全ての画素。 */
static void picture(const CANVAS *c, const char *text, int length, int face, int ppem, DWORD quality) {
    HGDIOBJ made = font(c, face, ppem, quality);
    key("picture", face, ppem, quality);
    put("\r\n");
    SetTextColor(c->dc, RGB(255, 255, 255));
    SetBkMode(c->dc, TRANSPARENT);
    wash(c, 0);
    TextOutA(c->dc, 1, 0, text, length);
    dump(c);
    unfont(c, made);
}

void entry(void) {
    /* ゲームを */
    static const char KANA[] = "\x83\x51\x81\x5b\x83\x80\x82\xf0";
    /* 起動メニュー画面設定閉じる */
    static const char MENU[] = "\x8b\x4e\x93\xae\x83\x81\x83\x6a\x83\x85\x81\x5b\x89\xe6\x96\xca\x90\xdd\x92\xe8\x95\xc2\x82\xb6\x82\xe9";
    static const char LATIN[] = "\"OTjy\" (640x480) W_g@";
    static const int LISTED[] = {11, 12, 16, 22};
    CANVAS small;
    CANVAS deep;
    int face;
    int ppem;
    int q;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("textstrike: start\r\n");
    small = canvas(28, 14, 24);
    deep = canvas(330, 30, 32);
    if (small.bits == NULL || deep.bits == NULL) {
        ExitProcess(1);
    }
    for (face = 0; face < 2; face++) {
        for (q = 0; q < 2; q++) {
            for (i = 0; i < 4; i++) {
                widths(&deep, face, LISTED[i], QUALITIES[q]);
            }
            /* 9 画素までのビットマップは、等幅の面の仮名だけにある。 */
            for (ppem = 7; ppem < 10 && face == 1; ppem++) {
                strings(&deep, KANA, sizeof KANA - 1, face, ppem, QUALITIES[q]);
            }
            for (ppem = 10; ppem < 23; ppem++) {
                strings(&deep, MENU, sizeof MENU - 1, face, ppem, QUALITIES[q]);
                strings(&deep, LATIN, sizeof LATIN - 1, face, ppem, QUALITIES[q]);
            }
        }
    }
    for (face = 0; face < 2; face++) {
        doubles(&deep, face, 400);
        doubles(&deep, face, 700);
    }
    for (q = 0; q < 2; q++) {
        picture(&small, "\x8b\x4e\"", 3, 0, 11, QUALITIES[q]);
        picture(&small, "\x82\xf0", 2, 1, 8, QUALITIES[q]);
    }
    for (face = 0; face < 2; face++) {
        for (q = 0; q < 7; q++) {
            put("quality.");
            put_hex((DWORD)face);
            put(".");
            put_hex((DWORD)q);
            put("=");
            for (ppem = 10; ppem < (q == 4 ? 21 : 23); ppem++) {
                put_hex(drawn(&deep, MENU, sizeof MENU - 1, face, ppem, (DWORD)q));
                put(" ");
                put_hex(drawn(&deep, LATIN, sizeof LATIN - 1, face, ppem, (DWORD)q));
                put(" ");
            }
            put("\r\n");
        }
    }
    ExitProcess(42);
}
