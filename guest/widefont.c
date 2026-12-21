/*
 * W の書体の関数の縦断シナリオ (gdi32 の EnumFontFamiliesExW・CreateFontW・GetOutlineTextMetricsW・TextOutW・
 * GetCharABCWidthsFloatW・GetTextExtentPoint32W)。体験版 47d8 (BGI) の起動と同じ順に、「ＭＳ ゴシック」を文字集合ごとに
 * 列挙し、高さ 64・幅 32・太さ 100・品質 PROOF の書体を、色の表が白から黒へ並ぶ 8 ビットの DIB に選び、
 * 書体の寸法を読んで 1 文字を描く。DIB の値がそのまま字の濃さになる。
 *
 * - enum.<文字集合>: 呼び戻しごとの LOGFONTW・名前・様式・文字の集まりの名前・NEWTEXTMETRICW の始め・種類と、関数の値。
 * - outline.*: OUTLINETEXTMETRICW の全てのバイトと、後ろの文字列。
 * - <文字>.row.<行>: 描いた後の DIB の行 (左から、一画素 2 桁。白だけの行は書かない)。
 * - smoothing: 文字の平滑化の設定 (字の濃さはこれに依る)。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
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
#define WIDTH 128
#define HEIGHT 96

static const WCHAR gothic[] = {0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
static const WCHAR missing[] = {'N', 'o', 'S', 'u', 'c', 'h', 'F', 'a', 'c', 'e', 0};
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
    if (calls <= 4) {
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
        for (i = 0; i < 24; i++) {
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

static void setting(const char *name, UINT action) {
    DWORD value = 0;
    SystemParametersInfoA(action, 0, &value, 0);
    line(name, value);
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

static void draw(HDC dc, const char *name, const WCHAR *text, int count, BYTE fill) {
    int x, y;
    DWORD got;
    for (x = 0; x < WIDTH * HEIGHT; x++) {
        pixels[x] = fill;
    }
    SetLastError(MARK);
    got = (DWORD)TextOutW(dc, 0, 0, text, count);
    put(name);
    line(".drawn", got);
    put(name);
    line(".error", GetLastError());
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        const BYTE *row = pixels + y * WIDTH;
        int last = -1;
        for (x = 0; x < WIDTH; x++) {
            if (row[x] != fill) {
                last = x;
            }
        }
        if (last < 0) {
            continue;
        }
        put(name);
        put(".row.");
        put_byte((BYTE)y);
        put("=");
        for (x = 0; x <= last; x++) {
            put_byte(row[x]);
        }
        put("\r\n");
    }
}

void entry(void) {
    BITMAPINFO256 *info = (BITMAPINFO256 *)bitmap_info;
    static const WCHAR latin[] = {'a', 0};
    static const WCHAR kanji[] = {0x6F22, 0x3042, 0};
    HGDIOBJ font;
    HBITMAP bitmap;
    HDC dc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("widefont: start\r\n");
    setting("smoothing.on", 0x004A);
    setting("smoothing.type", 0x200A);
    setting("smoothing.contrast", 0x200C);
    setting("smoothing.orientation", 0x2012);
    list(0x80, gothic, 1);
    list(0x88, gothic, 1);
    list(0x86, gothic, 1);
    list(0x00, gothic, 1);
    list(0x01, gothic, 0);
    list(0x80, missing, 0);

    info->header.size = 40;
    info->header.width = WIDTH;
    info->header.height = -HEIGHT;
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
    SetLastError(MARK);
    font = CreateFontW(64, 32, 0, 0, 100, 0, 0, 0, 1, 4, 0, 2, 0, gothic);
    line("font.made", font != NULL);
    line("font.error", GetLastError());
    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(dc, info, DIB_RGB_COLORS, (LPVOID *)&pixels, NULL, 0);
    SelectObject(dc, bitmap);
    SelectObject(dc, font);
    outline_metrics(dc);
    measure(dc, "latin", latin[0]);
    measure(dc, "kanji", kanji[0]);
    measure(dc, "kana", kanji[1]);
    draw(dc, "latin", latin, 1, 0);
    draw(dc, "latin_on_gray", latin, 1, 0x40);
    draw(dc, "two", kanji, 2, 0);
    put("widefont: exit\r\n");
    ExitProcess(42);
}
