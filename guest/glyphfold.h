/*
 * GetGlyphOutline の形を FNV-1a にまとめる道具の、文字の並びによらない部分。glyphs.h と glyphchar.c が使う。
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

#define GGO_BITMAP 1u
#define GGO_GRAY2_BITMAP 4u
#define GGO_GRAY4_BITMAP 5u
#define GGO_GRAY8_BITMAP 6u
#define ROOM 0x40000u
#define NOTHING 2166136261u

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
