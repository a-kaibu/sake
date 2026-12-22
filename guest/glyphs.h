/*
 * CP932 の文字の形 (GetGlyphOutlineW) を FNV-1a にまとめる道具。glyphsteps.h と glyphadvance.c が使う。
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

/* 先のバイトの次 (0 は 1 バイトの字)。外字 (0xF0 から 0xF9) は飛ばす。 */
static DWORD next_lead(DWORD lead) {
    return lead == 0 ? 0x81 : lead == 0x9F ? 0xE0 : lead == 0xEF ? 0xFA : lead + 1;
}

/* 先のバイト lead と後のバイト trail の字。CP932 に無い並びは 0。 */
static WCHAR decoded(DWORD lead, DWORD trail) {
    char bytes[2];
    WCHAR wide;
    int len = 0;
    if (lead != 0) {
        bytes[len++] = (char)lead;
    }
    bytes[len++] = (char)trail;
    if (trail == 0x7F || (lead == 0 && trail > 0x7E && (trail < 0xA1 || trail > 0xDF)) ||
        MultiByteToWideChar(932, MB_ERR_INVALID_CHARS, bytes, len, &wide, 1) != 1) {
        return 0;
    }
    return wide;
}
