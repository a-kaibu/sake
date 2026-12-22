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

static const WCHAR gothic[] = {0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
static BYTE bitmap_info[sizeof(BITMAPINFO256)];
static DWORD outline[256];
static BYTE *pixels;
static int calls;
static int stop_after;

static void put_byte(BYTE value) {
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
    if (calls <= 8) {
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

static void outline_metrics(HDC dc) {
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

static void measure(HDC dc, const char *name, WCHAR unit) {
    DWORD widths[3] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
    LONG size[2] = {-1, -1};
    DWORD got;
    SetLastError(MARK);
    got = (DWORD)GetCharABCWidthsFloatW(dc, unit, unit, widths);
    put(name);
    put(".abc=");
    put_hex(got);
    put(" a=");
    put_hex(widths[0]);
    put(" b=");
    put_hex(widths[1]);
    put(" c=");
    put_hex(widths[2]);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    got = (DWORD)GetTextExtentPoint32W(dc, &unit, 1, size);
    put(" extent=");
    put_hex(got);
    put(" cx=");
    put_hex((DWORD)size[0]);
    put(" cy=");
    put_hex((DWORD)size[1]);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* 幅 `width`・高さ `height` (上の行から) の、色の表が白から黒へ並ぶ 8 ビットの DIB を選んだメモリ DC。画素は `pixels`。 */
static HDC gray_dc(LONG width, LONG height) {
    BITMAPINFO256 *info = (BITMAPINFO256 *)bitmap_info;
    HDC dc;
    DWORD i;
    info->header.size = 40;
    info->header.width = width;
    info->header.height = -height;
    info->header.planes = 1;
    info->header.bit_count = 8;
    info->header.clr_used = 256;
    for (i = 0; i < 256; i++) {
        BYTE level = (BYTE)(255u - i);
        info->colors[i].blue = level;
        info->colors[i].green = level;
        info->colors[i].red = level;
        info->colors[i].reserved = 0;
    }
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, info, DIB_RGB_COLORS, (LPVOID *)&pixels, NULL, 0));
    return dc;
}

#endif
