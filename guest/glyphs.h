/*
 * CP932 の文字の形 (GetGlyphOutlineW) を FNV-1a にまとめる道具。glyphrows.h と glyphsweep.h が使う。
 */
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
#define ROOM 0x40000u
#define NOTHING 2166136261u
/* 数えるだけで形を尋ねない字。読む前に定める。 */
#ifndef LEFT_OUT
#define LEFT_OUT 0
#endif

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

/* 字 ch の必要な大きさ・GLYPHMETRICS・書かれた全てのバイトをハッシュに足す。 */
static DWORD glyph(HDC dc, DWORD hash, WCHAR ch, UINT format) {
    GLYPHMETRICS metrics = { 0, 0, { 0, 0 }, 0, 0 };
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

/* 先のバイトの次 (0 は 1 バイトの字)。外字 (0xF0 から 0xF9) は飛ばす。 */
static DWORD next_lead(DWORD lead) {
    return lead == 0 ? 0x81 : lead == 0x9F ? 0xE0 : lead == 0xEF ? 0xFA : lead + 1;
}

/* 先のバイト lead の字を step 字ごとに 1 字、ハッシュに足す。seen は通しの字の番号、count は足した字の数。 */
static DWORD row(HDC dc, DWORD hash, DWORD lead, UINT format, DWORD step, DWORD *seen, DWORD *count) {
    DWORD trail;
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
        if ((*seen)++ % step == 0 && wide != LEFT_OUT) {
            hash = glyph(dc, hash, wide, format);
            (*count)++;
        }
    }
    return hash;
}
