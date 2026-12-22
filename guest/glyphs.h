/*
 * CP932 の文字の形 (GetGlyphOutlineW) を FNV-1a にまとめる道具。glyphsteps.h と glyphadvance.c が使う。
 */
#include "glyphfold.h"

IMPORT int WINAPI MultiByteToWideChar(UINT page, DWORD flags, const char *bytes, int len, WCHAR *wide, int room);

#define MB_ERR_INVALID_CHARS 8u
/* 数えるだけで形を尋ねない字。読む前に定める。 */
#ifndef LEFT_OUT
#define LEFT_OUT 0
#endif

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
