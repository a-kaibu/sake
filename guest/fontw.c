/*
 * CreateFontIndirectW の縦断シナリオ (gdi32、日本語版 Windows の 932 で測る)。体験版 9e38 は LOGFONTW (高さ -19・
 * 太さ 400・SHIFTJIS_CHARSET・精度 7・FIXED_PITCH・名前「ＭＳ ゴシック」) からフォントを作る。
 *
 * 作ったフォントを GetObjectA (大きさ 60) で読み戻し、名前の前の 28 バイトを 4 バイトずつと、名前のバイトを NUL まで
 * 16 進で書く。体験版と同じ形のフォントはメモリの DC に選んで GetTextFaceA の答えと名前のバイト、GetTextMetricsA の
 * 高さと上がりも書く (他の名前は Windows ではフォントの対応づけで ＭＳ ゴシック に代わる)。
 * 各行の前に最後のエラーを 1234 にし、答えと最後のエラーを書く:
 * - 体験版と同じ LOGFONTW、ASCII の名前、31 単位と 32 単位 (NUL の無い) の ASCII の名前、932 で 32 バイトになる
 *   16 文字の名前、NULL。
 */
#include "out.h"
#include "gdi.h"

typedef unsigned short WCHAR;

typedef struct {
    LONG height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family;
    WCHAR face[32];
} LOGFONTW;

typedef struct {
    LONG height, ascent, descent, internal, external, ave, max, weight, overhang, aspect_x, aspect_y;
    unsigned char first, last, def, brk, italic, underlined, struck, pitch, charset;
} TEXTMETRICA;

IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LOGFONTW *font);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *out);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);

#define MARK 1234u

static unsigned char buffer[64];
static char face[64];

static void bytes_until_nul(const unsigned char *at, int most) {
    int i;
    for (i = 0; i < most && at[i] != 0; i++) {
        put(" ");
        put_hex((DWORD)at[i]);
    }
    put(i < most ? " nul" : " cut");
}

static void make(HDC dc, const char *name, const LOGFONTW *logfont, int select) {
    HGDIOBJ font;
    HGDIOBJ old;
    DWORD error;
    int got;
    int i;
    TEXTMETRICA metrics;
    SetLastError(MARK);
    font = CreateFontIndirectW(logfont);
    error = GetLastError();
    put(name);
    put(" ok=");
    put_hex(font != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (font == NULL) {
        return;
    }
    for (i = 0; i < 64; i++) {
        buffer[i] = 0xEE;
        face[i] = (char)0xEE;
    }
    got = GetObjectA(font, 60, buffer);
    put("  got=");
    put_hex((DWORD)got);
    put(" words:");
    for (i = 0; i < 28; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    put("\r\n  face:");
    bytes_until_nul(buffer + 28, 32);
    put("\r\n");
    if (!select) {
        DeleteObject(font);
        return;
    }
    old = SelectObject(dc, font);
    SetLastError(MARK);
    got = GetTextFaceA(dc, 64, face);
    put("  textface=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" bytes:");
    bytes_until_nul((const unsigned char *)face, 64);
    put("\r\n");
    SetLastError(MARK);
    got = GetTextMetricsA(dc, &metrics);
    put("  metrics=");
    put_hex((DWORD)got);
    put(" height=");
    put_hex((DWORD)metrics.height);
    put(" ascent=");
    put_hex((DWORD)metrics.ascent);
    put(" ave=");
    put_hex((DWORD)metrics.ave);
    put(" charset=");
    put_hex((DWORD)metrics.charset);
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(font);
}

static void base(LOGFONTW *font) {
    int i;
    font->height = -19;
    font->width = 0;
    font->escapement = 0;
    font->orientation = 0;
    font->weight = 400;
    font->italic = 0;
    font->underline = 0;
    font->strike_out = 0;
    font->char_set = 0x80;
    font->out_precision = 7;
    font->clip_precision = 0;
    font->quality = 0;
    font->pitch_and_family = 1;
    for (i = 0; i < 32; i++) {
        font->face[i] = 0;
    }
}

void entry(void) {
    static const WCHAR gothic[] = { 0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0 };
    static const WCHAR arial[] = { 'A', 'r', 'i', 'a', 'l', 0 };
    LOGFONTW font;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontw: start\r\n");
    dc = CreateCompatibleDC(NULL);
    base(&font);
    for (i = 0; gothic[i] != 0; i++) {
        font.face[i] = gothic[i];
    }
    make(dc, "trial", &font, 1);
    base(&font);
    font.char_set = 0;
    for (i = 0; arial[i] != 0; i++) {
        font.face[i] = arial[i];
    }
    make(dc, "arial", &font, 0);
    base(&font);
    for (i = 0; i < 31; i++) {
        font.face[i] = (WCHAR)('a' + i % 26);
    }
    make(dc, "ascii31", &font, 0);
    base(&font);
    for (i = 0; i < 32; i++) {
        font.face[i] = (WCHAR)('a' + i % 26);
    }
    make(dc, "ascii32", &font, 0);
    base(&font);
    for (i = 0; i < 16; i++) {
        font.face[i] = 0x30B4;
    }
    make(dc, "wide16", &font, 0);
    SetLastError(MARK);
    put("null ok=");
    put_hex(CreateFontIndirectW(NULL) != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    put("fontw: end\r\n");
    ExitProcess(42);
}
