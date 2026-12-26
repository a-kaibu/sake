/* usp10 (Uniscribe) の関数の宣言と、測るゲストが共に使う書き方。 */
#ifndef SAKE_GUEST_USPDECL_H
#define SAKE_GUEST_USPDECL_H

#include "answer.h"
#include "gdi.h"
#include "number.h"

typedef unsigned short WCHAR;
/* SCRIPT_ITEM。 */
typedef struct {
    LONG at;
    WORD analysis;
    WORD state;
} ITEM;

IMPORT LONG WINAPI ScriptItemize(const WCHAR *text, int count, int room, const DWORD *control, const WORD *state, ITEM *items, int *found);
IMPORT LONG WINAPI ScriptBreak(const WCHAR *text, int count, const WORD *analysis, BYTE *attributes);
IMPORT LONG WINAPI ScriptApplyDigitSubstitution(const DWORD *digits, DWORD *control, WORD *state);
IMPORT LONG WINAPI ScriptJustify(const WORD *visible, const int *steps, int count, int dx, int kashida, int *justified);
IMPORT LONG WINAPI ScriptCPtoX(int at, BOOL trailing, int chars, int glyphs, const WORD *clusters, const WORD *visible, const int *steps, const WORD *analysis, int *x);
IMPORT LONG WINAPI ScriptXtoCP(int x, int chars, int glyphs, const WORD *clusters, const WORD *visible, const int *steps, const WORD *analysis, int *at, int *trailing);
IMPORT LONG WINAPI ScriptFreeCache(void **cache);
IMPORT LONG WINAPI ScriptShape(HDC dc, void **cache, const WCHAR *text, int count, int room, WORD *analysis, WORD *glyphs, WORD *clusters, WORD *visible, int *made);
IMPORT LONG WINAPI ScriptPlace(HDC dc, void **cache, const WORD *glyphs, int count, const WORD *visible, WORD *analysis, int *steps, void *offsets, void *abc);
IMPORT LONG WINAPI ScriptTextOut(HDC dc, void **cache, int x, int y, UINT options, const RECT *rect, const WORD *analysis, const WCHAR *reserved, int zero, const WORD *glyphs, int count, const int *steps, const int *justified, const void *offsets);
IMPORT LONG WINAPI ScriptStringAnalyse(HDC dc, const void *text, int count, int glyphs, int charset, DWORD flags, int width, const DWORD *control, const WORD *state, const int *steps, const void *tabs, const BYTE *in_class, void **made);
IMPORT LONG WINAPI ScriptStringFree(void **made);
IMPORT LONG WINAPI ScriptStringCPtoX(void *made, int at, BOOL trailing, int *x);
IMPORT LONG WINAPI ScriptStringXtoCP(void *made, int x, int *at, int *trailing);
IMPORT LONG WINAPI ScriptStringGetLogicalWidths(void *made, int *widths);
IMPORT LONG WINAPI ScriptStringOut(void *made, int x, int y, UINT options, const RECT *rect, int first, int last, BOOL disabled);
IMPORT const BYTE *WINAPI ScriptString_pLogAttr(void *made);
IMPORT const DWORD *WINAPI ScriptString_pSize(void *made);
IMPORT const DWORD *WINAPI ScriptString_pcOutChars(void *made);

/* 種を固定した乱数。 */
static DWORD seed = 12345;
static inline DWORD next(DWORD bound) {
    seed = seed * 1103515245u + 12345u;
    return (seed >> 16) % bound;
}

/* 決まった桁数の十六進。 */
static inline void digits(DWORD value, int count) {
    static const char D[] = "0123456789abcdef";
    char text[9];
    int i;
    for (i = 0; i < count; i++) {
        text[i] = D[value >> (4 * (count - 1 - i)) & 15];
    }
    text[count] = 0;
    put(text);
}

/* 十進の並び。 */
static inline void row(const int *at, int count) {
    int i;
    for (i = 0; i < count; i++) {
        number(at[i]);
        put(i + 1 < count ? "," : "");
    }
    put(" ");
}

/* 16 ビットの語の並びを十進で。 */
static inline void shorts(const WORD *at, int count) {
    int i;
    for (i = 0; i < count; i++) {
        number(at[i]);
        put(i + 1 < count ? "," : "");
    }
    put(" ");
}

/* 答えの続きに書く、名前の付いた語の並び (十進)。 */
static inline void shown(const char *name, const int *at, int count) {
    put(name);
    put(": ");
    row(at, count);
    put("\r\n");
}

#endif
