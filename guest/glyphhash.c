/*
 * GetGlyphOutlineW の形を CP932 の全ての文字で確かめるゲスト。msgothic.ttc の MS PGothic の字を GGO で受け取り、
 * GLYPHMETRICS・必要な大きさ・書かれた全てのバイトの FNV-1a を、先のバイトごとに 1 行で書く (行は字の数とハッシュ)。
 *
 * - 高さ -24・太さ 400 の GGO_GRAY8_BITMAP と GGO_BITMAP は全ての字。
 * - 太さ 700、GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP、他の高さは 16 字ごとに 1 字。
 * 1 バイトの字は先のバイト 0 の行にまとめる。外字 (0xF0 から 0xF9) と、CP932 に無い並びは飛ばす。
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
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *buffer,
                                     const DWORD *matrix);
IMPORT int WINAPI MultiByteToWideChar(UINT page, DWORD flags, const char *bytes, int len, WCHAR *wide, int room);

#define MB_ERR_INVALID_CHARS 8u
#define GGO_BITMAP 1u
#define GGO_GRAY2_BITMAP 4u
#define GGO_GRAY4_BITMAP 5u
#define GGO_GRAY8_BITMAP 6u
#define ROOM 65536u

/* MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。 */
static const DWORD IDENTITY[4] = { 0x00010000u, 0, 0, 0x00010000u };

static BYTE buffer[ROOM];

static DWORD fold(DWORD hash, const void *from, DWORD len) {
    const BYTE *bytes = (const BYTE *)from;
    DWORD i;
    for (i = 0; i < len; i++) {
        hash = (hash ^ bytes[i]) * 16777619u;
    }
    return hash;
}

/* 字 ch の形をハッシュに足す。 */
static DWORD glyph(HDC dc, DWORD hash, WCHAR ch, UINT format) {
    GLYPHMETRICS metrics;
    DWORD need = GetGlyphOutlineW(dc, ch, format, &metrics, 0, NULL, IDENTITY);
    hash = fold(hash, &need, sizeof(need));
    hash = fold(hash, &metrics, sizeof(metrics));
    if (need != 0 && need <= ROOM) {
        DWORD got = GetGlyphOutlineW(dc, ch, format, &metrics, need, buffer, IDENTITY);
        hash = fold(hash, &got, sizeof(got));
        hash = fold(hash, &metrics, sizeof(metrics));
        hash = fold(hash, buffer, need);
    }
    return hash;
}

/* 高さと太さと形式の一組。step 字ごとに 1 字を尋ねる。 */
static void sweep(HDC dc, int height, int weight, UINT format, DWORD step) {
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, 0x80, 0, 0, 0, 0, "MS PGothic");
    HGDIOBJ old = SelectObject(dc, font);
    DWORD lead;
    DWORD seen = 0;
    put("height=");
    put_hex((DWORD)height);
    put(" weight=");
    put_hex((DWORD)weight);
    put(" format=");
    put_hex(format);
    put("\r\n");
    for (lead = 0; lead <= 0xFC; lead = lead == 0 ? 0x81 : lead == 0x9F ? 0xE0 : lead == 0xEF ? 0xFA : lead + 1) {
        DWORD trail;
        DWORD count = 0;
        DWORD hash = 2166136261u;
        for (trail = lead == 0 ? 0x20 : 0x40; trail <= 0xFC; trail++) {
            char bytes[2];
            WCHAR wide;
            int len = 0;
            if (lead != 0) {
                bytes[len++] = (char)lead;
            }
            bytes[len++] = (char)trail;
            if (trail == 0x7F || (lead == 0 && trail > 0x7E && (trail < 0xA1 || trail > 0xDF)) ||
                MultiByteToWideChar(932, MB_ERR_INVALID_CHARS, bytes, len, &wide, 1) != 1) {
                continue;
            }
            if (seen++ % step == 0) {
                hash = glyph(dc, hash, wide, format);
                count++;
            }
        }
        put("  lead=");
        put_hex(lead);
        put(" count=");
        put_hex(count);
        put(" hash=");
        put_hex(hash);
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphhash: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 400, GGO_GRAY8_BITMAP, 1);
    sweep(dc, -24, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -24, 400, GGO_BITMAP, 1);
    sweep(dc, -24, 700, GGO_GRAY2_BITMAP, 16);
    sweep(dc, -24, 400, GGO_GRAY4_BITMAP, 16);
    sweep(dc, -20, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -36, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -48, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -64, 400, GGO_GRAY8_BITMAP, 16);
    DeleteDC(dc);
    put("glyphhash: end\r\n");
    ExitProcess(42);
}
