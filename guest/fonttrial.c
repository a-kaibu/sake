/*
 * 機械のフォント (msgothic.ttc の MS PGothic) の GetTextExtentPoint32W と GetGlyphOutlineW。吉里吉里 (体験版 9ecf) は
 * 高さ -24・SHIFTJIS_CHARSET の ＭＳ Ｐゴシックで、文字ごとに幅を尋ねてから GGO_GRAY8_BITMAP の形を受け取って描く。
 *
 * 名前は英語 (MS PGothic) で選ぶ (コードページ 1252 の Windows でも 932 でも同じ面を選ぶ)。各呼び出しの前に
 * 最後のエラーを 1234 にし、変わったときだけ書く (幅を尋ねた後の 0 は実行ごとに変わるので書かない)。
 * - 幅: ASCII・かな・漢字・半角カナの 1 文字、いくつかの文字列、長さ 0。
 * - 形: GLYPHMETRICS、必要な大きさ、GGO_GRAY8_BITMAP の行 (0-64 を '0' からの 1 文字で書く、行末の 0 は書かない)。
 * - 4 つの文字は GGO_BITMAP・GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP も。
 * - 大きさの足りないバッファ、大きいバッファ、NULL の DC、既定のビットマップのフォント。
 */
#include "out.h"
#include "gdi.h"

typedef unsigned short WCHAR;

typedef struct {
    UINT box_x;
    UINT box_y;
    POINT origin;
    short inc_x;
    short inc_y;
} GLYPHMETRICS;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline,
                                  DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality,
                                  DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int len, void *size);
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *buffer,
                                     const DWORD *matrix);

#define MARK 1234u
#define GGO_BITMAP 1u
#define GGO_GRAY2_BITMAP 4u
#define GGO_GRAY4_BITMAP 5u
#define GGO_GRAY8_BITMAP 6u
#define ROOM 8192

/* MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。 */
static const DWORD IDENTITY[4] = { 0x00010000u, 0, 0, 0x00010000u };

static const WCHAR WIDE[] = {
    0x3000, 0x3001, 0x3002, 0x300C, 0x300D, 0x3042, 0x3044, 0x3046, 0x3048, 0x304A, 0x3057, 0x3066, 0x306E, 0x3093,
    0x30A2, 0x30AF, 0x30B7, 0x30C3, 0x30E3, 0x30F3, 0x30FC, 0x4E00, 0x4EBA, 0x65E5, 0x672C, 0x5370, 0x9451, 0x8A9E,
    0x9B31, 0x2026, 0xFF01, 0xFF21, 0xFF71, 0xFF9F, 0x00A9, 0x00E9,
};

static BYTE buffer[ROOM];

static void put_error(void) {
    DWORD error = GetLastError();
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
}

/*
 * 文字の幅を尋ねた後の最後のエラー。同じ CI の Windows でも、ASCII の幅の後は実行によって 1234 のままにも 0 にもなる
 * (かなと漢字の後はどちらの実行でも 0)。実行ごとに変わる値は書かないので、1234 と 0 のどちらでもない時だけ書く。
 */
static void put_width_error(void) {
    if (GetLastError() != 0) {
        put_error();
    }
}

static void extent(HDC dc, const char *name, const WCHAR *text, int len) {
    DWORD size[2] = { 0xEEEEEEEEu, 0xEEEEEEEEu };
    BOOL ok;
    SetLastError(MARK);
    ok = GetTextExtentPoint32W(dc, text, len, size);
    put(name);
    put(" extent=");
    put_hex((DWORD)ok);
    put_width_error();
    put(" ");
    put_hex(size[0]);
    put_hex(size[1]);
    put("\r\n");
}

static void put_metrics(const GLYPHMETRICS *m) {
    put(" box=");
    put_hex(m->box_x);
    put_hex(m->box_y);
    put(" origin=");
    put_hex((DWORD)m->origin.x);
    put_hex((DWORD)m->origin.y);
    put(" inc=");
    put_hex((DWORD)(LONG)m->inc_x);
    put_hex((DWORD)(LONG)m->inc_y);
}

static void clear(GLYPHMETRICS *m) {
    BYTE *bytes = (BYTE *)m;
    int i;
    for (i = 0; i < (int)sizeof(*m); i++) {
        bytes[i] = 0xEE;
    }
    for (i = 0; i < ROOM; i++) {
        buffer[i] = 0xEE;
    }
}

/* 形を 1 行に: gray は 1 バイト 1 文字、GGO_BITMAP は 1 ビット 1 文字。行の幅は枠の幅を DWORD に揃えたバイト数で、
 * 枠の高さより下の行があれば続けて書く。 */
static void put_rows(DWORD need, UINT across, int gray) {
    static char text[512];
    DWORD stride = ((gray ? across : (across + 7) / 8) + 3) & ~3u;
    UINT rows = stride == 0 ? 0 : need / stride;
    UINT y;
    for (y = 0; y < rows; y++) {
        DWORD width = gray ? stride : stride * 8;
        DWORD end = 0;
        DWORD x;
        if (width > sizeof(text) - 1) {
            width = sizeof(text) - 1;
        }
        for (x = 0; x < width; x++) {
            const BYTE *row = buffer + y * stride;
            unsigned value = gray ? row[x] : (row[x / 8] >> (7 - x % 8)) & 1u;
            text[x] = (char)(value > 64 ? '!' : '0' + value);
            if (value != 0) {
                end = x + 1;
            }
        }
        text[end] = 0;
        put("  ");
        put(text);
        put("\r\n");
    }
}

static void glyph(HDC dc, unsigned ch, UINT format) {
    GLYPHMETRICS metrics;
    DWORD need;
    DWORD got;
    clear(&metrics);
    put("glyph ");
    put_hex(ch);
    put(" format=");
    put_hex(format);
    SetLastError(MARK);
    need = GetGlyphOutlineW(dc, ch, format, &metrics, 0, NULL, IDENTITY);
    put(" need=");
    put_hex(need);
    put_error();
    put_metrics(&metrics);
    if (need == 0 || need > ROOM) {
        put("\r\n");
        return;
    }
    SetLastError(MARK);
    clear(&metrics);
    got = GetGlyphOutlineW(dc, ch, format, &metrics, need, buffer, IDENTITY);
    if (got != need) {
        put(" got=");
        put_hex(got);
    }
    put_error();
    put_metrics(&metrics);
    put("\r\n");
    put_rows(need, metrics.box_x, format != GGO_BITMAP);
}

/* 大きさ size のバッファで 's' を尋ね、答えと、書かれたバイトの数を書く。 */
static void sized(HDC dc, const char *name, DWORD size, int with_metrics) {
    GLYPHMETRICS metrics;
    DWORD got;
    DWORD touched = 0;
    DWORD beyond = 0;
    int i;
    clear(&metrics);
    SetLastError(MARK);
    got = GetGlyphOutlineW(dc, 's', GGO_GRAY8_BITMAP, &metrics, size, with_metrics ? buffer : NULL, IDENTITY);
    put(name);
    put("=");
    put_hex(got);
    put_error();
    put_metrics(&metrics);
    for (i = 0; i < ROOM; i++) {
        if (buffer[i] != 0xEE) {
            touched = (DWORD)i + 1;
        }
    }
    put(" touched=");
    put_hex(touched);
    /* 形の後ろ (s の形は 0x84 バイト) に書いた 0 でないバイトの数。 */
    for (i = 0x84; i < (int)touched; i++) {
        beyond += buffer[i] != 0;
    }
    put(" beyond=");
    put_hex(beyond);
    put("\r\n");
}

static void face(HDC dc, int weight) {
    static const WCHAR script[] = { 's', 'c', 'r', 'i', 'p', 't' };
    static const WCHAR mixed[] = { 'A', 0x3042, ' ', 0x65E5, 0xFF71 };
    HGDIOBJ font = CreateFontA(-24, 0, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS PGothic");
    HGDIOBJ old = SelectObject(dc, font);
    DWORD need;
    GLYPHMETRICS metrics;
    unsigned ch;
    int i;
    line("weight", (DWORD)weight);
    extent(dc, "script", script, 6);
    extent(dc, "mixed", mixed, 5);
    extent(dc, "empty", script, 0);
    for (ch = 0x20; ch <= 0x7E; ch++) {
        WCHAR one = (WCHAR)ch;
        extent(dc, "ascii", &one, 1);
        glyph(dc, ch, GGO_GRAY8_BITMAP);
    }
    for (i = 0; i < (int)(sizeof(WIDE) / sizeof(WIDE[0])); i++) {
        put_hex(WIDE[i]);
        extent(dc, "", &WIDE[i], 1);
        glyph(dc, WIDE[i], GGO_GRAY8_BITMAP);
    }
    for (i = 0; i < 4; i++) {
        static const WCHAR some[4] = { 's', 'g', 0x3042, 0x9B31 };
        glyph(dc, some[i], GGO_BITMAP);
        glyph(dc, some[i], GGO_GRAY2_BITMAP);
        glyph(dc, some[i], GGO_GRAY4_BITMAP);
    }
    need = GetGlyphOutlineW(dc, 's', GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    sized(dc, "short", need - 1, 1);
    sized(dc, "over", need + 64, 1);
    sized(dc, "size.null", need, 0);
    sized(dc, "zero.buffer", 0, 1);
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    static const WCHAR one[] = { 's' };
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fonttrial: start\r\n");
    dc = CreateCompatibleDC(NULL);
    extent(NULL, "null.dc", one, 1);
    put("null.dc ");
    glyph(NULL, 's', GGO_GRAY8_BITMAP);
    put("stock ");
    glyph(dc, 's', GGO_GRAY8_BITMAP);
    face(dc, 400);
    face(dc, 700);
    DeleteDC(dc);
    put("fonttrial: end\r\n");
    ExitProcess(42);
}
