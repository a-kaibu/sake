/*
 * システムのフォント (ＭＳ ゴシック) を名前で作って選び、テキストの計測を測る。
 * フォントは登録しない — CreateFontIndirectA の名前の一致でシステムのフォントが載る。
 * 実機のフォントのファイルが要るので、偽のホストでは試験が実機のファイルを読んで備える。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *logfont);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, unsigned first, unsigned last, void *widths);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ obj);
IMPORT BOOL WINAPI DeleteDC(HDC dc);

/* ＭＳ ゴシック (cp932) */
static const char FACE[] = "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e";

static void measure(HDC dc, const char *tag, const char *text, int len) {
    int size[2];
    int ok;
    size[0] = -1;
    size[1] = -1;
    ok = GetTextExtentPoint32A(dc, text, len, size);
    put(tag);
    put(" w=");
    put_hex((DWORD)size[0]);
    put(" h=");
    put_hex((DWORD)size[1]);
    put(" ok=");
    put_hex((DWORD)ok);
    put("\r\n");
}

void entry(void) {
    unsigned char logfont[60];
    HDC dc;
    HGDIOBJ font;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    /* 高さ -16 (最初の 4 バイト)、charset 0x80 (23 バイト目 — 斜体 16・下線 17・取り消し線 18 の後) */
    logfont[0] = 0xF0;
    logfont[1] = 0xFF;
    logfont[2] = 0xFF;
    logfont[3] = 0xFF;
    logfont[23] = 0x80;
    for (i = 0; FACE[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)FACE[i];
    }
    dc = CreateCompatibleDC(NULL);
    font = CreateFontIndirectA(logfont);
    line("font", font != NULL);
    if (!font) {
        put("gdifontsys: exit\r\n");
        ExitProcess(42);
    }
    SelectObject(dc, font);
    measure(dc, "hira", "\x82\xa0", 2);
    measure(dc, "kanji", "\x8a\xbf", 2);
    measure(dc, "abc", "abc", 3);
    measure(dc, "kata", "\xb6\xb7\xb8", 3);
    measure(dc, "mix", "a\x82\xa0" "b", 4);
    {
        unsigned char tm[53];
        int height;
        int ave;
        int max;
        for (i = 0; i < 53; i++) {
            tm[i] = 0;
        }
        if (GetTextMetricsA(dc, tm)) {
            height = tm[0] | (tm[1] << 8) | (tm[2] << 16) | ((int)tm[3] << 24);
            ave = tm[20] | (tm[21] << 8) | (tm[22] << 16) | ((int)tm[23] << 24);
            max = tm[24] | (tm[25] << 8) | (tm[26] << 16) | ((int)tm[27] << 24);
            line("tm.height", (DWORD)height);
            line("tm.ave", (DWORD)ave);
            line("tm.max", (DWORD)max);
        }
    }
    {
        int widths[1];
        widths[0] = -1;
        if (GetCharWidth32A(dc, 0x82a0u, 0x82a0u, widths)) {
            line("cw.hira", (DWORD)widths[0]);
        }
        widths[0] = -1;
        if (GetCharWidth32A(dc, 0x88bfu, 0x88bfu, widths)) {
            line("cw.kanji", (DWORD)widths[0]);
        }
    }
    DeleteObject(font);
    DeleteDC(dc);
    put("gdifontsys: exit\r\n");
    ExitProcess(42);
}
