/*
 * 太さと幅を指定した日本語の機械のフォント ("ＭＳ ゴシック") の GetTextMetricsA と GetGlyphOutlineA (GGO_GRAY8_BITMAP)
 * (体験版 e155、NeXAS の本文の書体: 高さ 17、幅 7、太さ 900、OUT_TT_ONLY_PRECIS、PROOF_QUALITY)。日本語版の Windows だけで動かす。
 *
 * 太さ 0・400・700・900 と幅 0・7・8 の組ごとに寸法を書き、一バイトと二バイトの文字の形を、大きさだけの呼び出しと画素の
 * 呼び出しで書く。形は一画素を一文字 ('0' から順に濃さ 0 から 64) にし、行の後ろの 0 は書かない。
 */
#include "out.h"
#include "gdi.h"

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
IMPORT DWORD WINAPI GetGlyphOutlineA(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *buffer,
                                     const DWORD *matrix);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

#define MARK 1234u
#define GGO_GRAY8_BITMAP 6u
#define ROOM 4096

static const DWORD IDENTITY[4] = {0x00010000u, 0, 0, 0x00010000u};
static const char GOTHIC[] = "\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e";
static const WORD CHARS[] = {0x20, 0x3c, 0x3e, 0x57, 0x69, 0x7c, 0x8140, 0x8141, 0x8142, 0x8160, 0x8175, 0x8176, 0x8250, 0x8260,
                             0x826e, 0x8273, 0x82a0, 0x82cd, 0x82f0, 0x8341, 0x8393, 0x88a4, 0x8ae4, 0x93fa, 0x967b};

static BYTE pixels[ROOM];

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void glyph(HDC dc, UINT ch) {
    static char text[128];
    GLYPHMETRICS metrics = {0, 0, {0, 0}, 0, 0};
    DWORD need;
    DWORD got;
    DWORD stride;
    UINT x;
    UINT y;
    SetLastError(MARK);
    need = GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, 0, NULL, IDENTITY);
    field("glyph ", ch);
    field(" need=", need);
    field(" error=", GetLastError());
    field(" box=", metrics.box_x);
    field(",", metrics.box_y);
    field(" origin=", (DWORD)metrics.origin.x);
    field(",", (DWORD)metrics.origin.y);
    field(" inc=", (DWORD)(LONG)metrics.inc_x);
    field(",", (DWORD)(LONG)metrics.inc_y);
    put("\r\n");
    if (need == 0 || need > ROOM) {
        return;
    }
    got = GetGlyphOutlineA(dc, ch, GGO_GRAY8_BITMAP, &metrics, need, pixels, IDENTITY);
    if (got != need) {
        field("  got=", got);
        put("\r\n");
    }
    stride = need / metrics.box_y;
    for (y = 0; y < metrics.box_y; y++) {
        UINT end = 0;
        for (x = 0; x < stride && x < sizeof text - 1; x++) {
            BYTE value = pixels[y * stride + x];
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

static void font(HDC dc, int height, int width, int weight, DWORD quality) {
    static DWORD metrics[14];
    HGDIOBJ made = CreateFontA(height, width, 0, 0, weight, 0, 0, 0, 0x80, 7, 0, quality, 0, GOTHIC);
    HGDIOBJ old = SelectObject(dc, made);
    UINT i;
    field("font height=", (DWORD)height);
    field(" width=", (DWORD)width);
    field(" weight=", (DWORD)weight);
    field(" quality=", quality);
    put("\r\n");
    for (i = 0; i < 14; i++) {
        metrics[i] = 0;
    }
    SetLastError(MARK);
    field("  metrics=", (DWORD)GetTextMetricsA(dc, metrics));
    field(" error=", GetLastError());
    for (i = 0; i < 14; i++) {
        field(" ", metrics[i]);
    }
    put("\r\n");
    for (i = 0; i < sizeof CHARS / sizeof CHARS[0]; i++) {
        glyph(dc, CHARS[i]);
    }
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphbold: start\r\n");
    dc = CreateCompatibleDC(NULL);
    font(dc, 17, 7, 900, 2);
    font(dc, 17, 7, 700, 2);
    font(dc, 17, 7, 400, 2);
    font(dc, 17, 0, 900, 2);
    font(dc, 17, 8, 900, 2);
    font(dc, 17, 7, 900, 0);
    DeleteDC(dc);
    put("glyphbold: end\r\n");
    ExitProcess(42);
}
