/*
 * W の書体の関数を測るゲスト (widefont.c・meiryow.c・bigfont.c) に共通の型・書体の列挙・寸法の出力。
 */
#ifndef SAKE_WIDEFONT_H
#define SAKE_WIDEFONT_H

#include "gdi.h"
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    BYTE italic;
    BYTE underline;
    BYTE strike_out;
    BYTE char_set;
    BYTE out_precision;
    BYTE clip_precision;
    BYTE quality;
    BYTE pitch_and_family;
    WCHAR face[32];
} LOGFONTW;

typedef struct {
    LOGFONTW font;
    WCHAR full_name[64];
    WCHAR style[32];
    WCHAR script[32];
} ENUMLOGFONTEXW;

typedef int(CALLBACK *FONTENUMPROCW)(const ENUMLOGFONTEXW *font, const DWORD *metrics, DWORD type, LPARAM lparam);


IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT int WINAPI EnumFontFamiliesExW(HDC dc, LOGFONTW *font, FONTENUMPROCW proc, LPARAM lparam, DWORD flags);
IMPORT HGDIOBJ WINAPI CreateFontW(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline,
                                  DWORD strike_out, DWORD char_set, DWORD out_precision, DWORD clip_precision, DWORD quality,
                                  DWORD pitch_and_family, const WCHAR *face);
IMPORT UINT WINAPI GetOutlineTextMetricsW(HDC dc, UINT size, void *metrics);
IMPORT BOOL WINAPI TextOutW(HDC dc, int x, int y, const WCHAR *text, int count);
IMPORT BOOL WINAPI GetCharABCWidthsFloatW(HDC dc, UINT first, UINT last, DWORD *widths);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, LONG *size);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT flags);
IMPORT BOOL WINAPI GdiFlush(void);

#define MARK 1234u
#ifndef ROWS_MAX
#define ROWS_MAX 32
#endif
#ifndef ROWS_FIRST
#define ROWS_FIRST 1
#endif

__attribute__((unused)) static const WCHAR gothic[] = {0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
__attribute__((unused)) static BYTE bitmap_info[sizeof(BITMAPINFO256)];
__attribute__((unused)) static DWORD outline[256];
__attribute__((unused)) static BYTE *pixels;
static int calls;
static int stop_after;

__attribute__((unused)) static void put_byte(BYTE value) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[value >> 4];
    text[1] = digits[value & 15u];
    text[2] = 0;
    put(text);
}

static void put_units(const char *name, const WCHAR *text, int most) {
    put(name);
    while (most-- > 0 && *text != 0) {
        put_hex(*text);
        put(".");
        text++;
    }
}

static int CALLBACK each(const ENUMLOGFONTEXW *font, const DWORD *metrics, DWORD type, LPARAM lparam) {
    const DWORD *words = (const DWORD *)font;
    int i;
    calls++;
    if (calls >= ROWS_FIRST && calls <= ROWS_MAX) {
        put("  font=");
        for (i = 0; i < 7; i++) {
            put_hex(words[i]);
            put(",");
        }
        put_units(" face=", font->font.face, 32);
        put_units(" full=", font->full_name, 64);
        put_units(" style=", font->style, 32);
        put_units(" script=", font->script, 32);
        put(" metrics=");
        for (i = 0; i < 25; i++) {
            put_hex(metrics[i]);
            put(",");
        }
        put(" type=");
        put_hex(type);
        put(" lparam=");
        put_hex((DWORD)lparam);
        put("\r\n");
    }
    return calls == stop_after ? 0 : 7;
}

static void list(DWORD char_set, const WCHAR *face, int stop) {
    LOGFONTW font;
    HDC dc = GetDC(NULL);
    int got;
    DWORD i;
    BYTE *bytes = (BYTE *)&font;
    for (i = 0; i < sizeof(font); i++) {
        bytes[i] = 0;
    }
    font.char_set = (BYTE)char_set;
    for (i = 0; face[i] != 0; i++) {
        font.face[i] = face[i];
    }
    calls = 0;
    stop_after = stop;
    put("enum.");
    put_hex(char_set);
    put("\r\n");
    SetLastError(MARK);
    got = EnumFontFamiliesExW(dc, &font, each, 0x55, 0);
    put("  returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" calls=");
    put_hex((DWORD)calls);
    put("\r\n");
    ReleaseDC(NULL, dc);
}

__attribute__((unused)) static void outline_metrics(HDC dc) {
    UINT need, got, i;
    BYTE *bytes = (BYTE *)outline;
    SetLastError(MARK);
    need = GetOutlineTextMetricsW(dc, 0, NULL);
    line("outline.need", need);
    line("outline.need.error", GetLastError());
    for (i = 0; i < sizeof(outline); i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    got = GetOutlineTextMetricsW(dc, need, outline);
    line("outline.got", got);
    line("outline.got.error", GetLastError());
    put("outline.bytes=");
    for (i = 0; i < need && i < sizeof(outline); i++) {
        put_byte(bytes[i]);
        if ((i & 3u) == 3u) {
            put(".");
        }
    }
    put("\r\n");
    line("outline.after", bytes[need]);
    for (i = 0; i < sizeof(outline); i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    got = GetOutlineTextMetricsW(dc, 212, outline);
    line("outline.fixed", got);
    line("outline.fixed.error", GetLastError());
    line("outline.fixed.names", outline[49]);
    line("outline.fixed.size", outline[0]);
}

#endif
