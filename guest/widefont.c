/*
 * W の書体の関数の縦断シナリオ (gdi32 の EnumFontFamiliesExW・CreateFontW・GetOutlineTextMetricsW・TextOutW・
 * GetCharABCWidthsFloatW・GetTextExtentPoint32W)。体験版 47d8 (BGI) の起動と同じ順に、「ＭＳ ゴシック」を文字集合ごとに
 * 列挙し、高さ 64・幅 32・太さ 100・品質 PROOF の書体を、色の表が白から黒へ並ぶ 8 ビットの DIB に選び、
 * 書体の寸法を読んで 1 文字を描く。DIB の値がそのまま字の濃さになる。
 *
 * - enum.<文字集合>: 呼び戻しごとの LOGFONTW・名前・様式・文字の集まりの名前・NEWTEXTMETRICW の始め・種類と、関数の値。
 * - outline.*: OUTLINETEXTMETRICW の全てのバイトと、後ろの文字列。
 * - <文字>.ink.<行>・<文字>.kept.<行>: 描いた後の DIB の行の、黒 (0xFF) の画素と、描く前の値のままの画素 (一画素 1 ビット、左が上の桁)。
 * - glyph.<符号位置>: 一文字ずつの、描いた DIB の画素の要約と ABC の幅。
 * - <文字>.other: 白と黒と描く前の値の他の値の画素の数。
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
#define HEIGHT 72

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

/* DIB の行ごとに、値が `value` の画素を 1 にした桁 (左の画素が上の桁) を書く。0 だけの行は書かない。 */
static void plane(const char *name, const char *kind, BYTE value) {
    static const char digits[] = "0123456789abcdef";
    int x, y;
    for (y = 0; y < HEIGHT; y++) {
        const BYTE *row = pixels + y * WIDTH;
        char text[WIDTH / 4 + 1];
        int seen = 0;
        for (x = 0; x < WIDTH; x += 4) {
            int bits = (row[x] == value) << 3 | (row[x + 1] == value) << 2 | (row[x + 2] == value) << 1 | (row[x + 3] == value);
            text[x / 4] = digits[bits];
            seen |= bits;
        }
        text[WIDTH / 4] = 0;
        if (seen) {
            put(name);
            put(kind);
            put_byte((BYTE)y);
            put("=");
            put(text);
            put("\r\n");
        }
    }
}

static void draw(HDC dc, const char *name, int x0, int y0, const WCHAR *text, int count, BYTE fill) {
    int x;
    DWORD got, other = 0;
    for (x = 0; x < WIDTH * HEIGHT; x++) {
        pixels[x] = fill;
    }
    SetLastError(MARK);
    got = (DWORD)TextOutW(dc, x0, y0, text, count);
    put(name);
    line(".drawn", got);
    put(name);
    line(".error", GetLastError());
    GdiFlush();
    for (x = 0; x < WIDTH * HEIGHT; x++) {
        other += pixels[x] != fill && pixels[x] != 0 && pixels[x] != 0xFF;
    }
    put(name);
    line(".other", other);
    plane(name, ".ink.", 0xFF);
    if (fill != 0) {
        plane(name, ".kept.", fill);
    }
}

/* 一文字ずつ描いて画素を比べる文字 (続きの範囲と、離れた文字): ASCII、半角の片仮名、JIS の記号・仮名・ギリシャ・キリル・罫線、漢字 (第一・第二水準から等間隔)。
 * 輪郭の無い文字は入れない。 */
static const WCHAR runs[][2] = {
    {0x0021, 0x007E}, {0x00A7, 0x00A8}, {0x00B0, 0x00B1}, {0x0391, 0x03A1}, {0x03A3, 0x03A9}, {0x03B1, 0x03C1}, {0x03C3, 0x03C9}, {0x0410, 0x044F},
    {0x2018, 0x2019}, {0x201C, 0x201D}, {0x2020, 0x2021}, {0x2025, 0x2026}, {0x2032, 0x2033}, {0x2160, 0x2169}, {0x2190, 0x2193}, {0x2202, 0x2203},
    {0x2207, 0x2208}, {0x221D, 0x2220}, {0x2227, 0x222C}, {0x2234, 0x2235}, {0x2260, 0x2261}, {0x2266, 0x2267}, {0x226A, 0x226B}, {0x2282, 0x2283},
    {0x2286, 0x2287}, {0x2460, 0x2473}, {0x2500, 0x2503}, {0x250F, 0x2510}, {0x2513, 0x2514}, {0x2517, 0x2518}, {0x251B, 0x251D}, {0x2523, 0x2525},
    {0x252B, 0x252C}, {0x252F, 0x2530}, {0x2533, 0x2534}, {0x2537, 0x2538}, {0x253B, 0x253C}, {0x25A0, 0x25A1}, {0x25B2, 0x25B3}, {0x25BC, 0x25BD},
    {0x25C6, 0x25C7}, {0x25CE, 0x25CF}, {0x2605, 0x2606}, {0x3001, 0x3003}, {0x3005, 0x3015}, {0x3041, 0x3093}, {0x309B, 0x309E}, {0x30A1, 0x30F6},
    {0x30FB, 0x30FE}, {0x3231, 0x3232}, {0x32A4, 0x32A8}, {0x3322, 0x3323}, {0x3326, 0x3327}, {0x3349, 0x334A}, {0x337B, 0x337E}, {0x338E, 0x338F},
    {0x339C, 0x339E}, {0xFF03, 0xFF06}, {0xFF08, 0xFF5E}, {0xFF61, 0xFF9F}, {0xFFE0, 0xFFE3},
};
static const WCHAR units[] = {
    0x00B4, 0x00B6, 0x00D7, 0x00F7, 0x0401, 0x0451, 0x2010, 0x2015, 0x2030, 0x203B, 0x2103, 0x2116, 0x2121, 0x212B, 0x21D2, 0x21D4, 0x2200, 0x220B,
    0x2211, 0x221A, 0x2225, 0x222E, 0x223D, 0x2252, 0x22A5, 0x22BF, 0x2312, 0x250C, 0x2520, 0x2528, 0x253F, 0x2542, 0x254B, 0x25CB, 0x25EF, 0x2640,
    0x2642, 0x266A, 0x266D, 0x266F, 0x301D, 0x301F, 0x3239, 0x3303, 0x330D, 0x3314, 0x3318, 0x332B, 0x3336, 0x333B, 0x334D, 0x3351, 0x3357, 0x33A1,
    0x33C4, 0x33CD, 0xFF01, 0xFFE5, 0x4E57, 0x4E7E, 0x4E9E, 0x4F30, 0x4F75, 0x4FAB, 0x4FFA, 0x5019, 0x5121, 0x5189, 0x51C9, 0x51F6, 0x5244, 0x52B1,
    0x5360, 0x5398, 0x53E9, 0x542B, 0x5451, 0x54A4, 0x5545, 0x5634, 0x5713, 0x57A0, 0x584B, 0x5859, 0x58A8, 0x58F1, 0x592D, 0x5949, 0x5A36, 0x5B32,
    0x5B7A, 0x5BE1, 0x5C11, 0x5CED, 0x5D6C, 0x5DE7, 0x5E64, 0x5ECA, 0x5EF7, 0x5F66, 0x6012, 0x604B, 0x6063, 0x60F0, 0x6121, 0x6182, 0x6191, 0x61FF,
    0x623F, 0x62B9, 0x62CF, 0x62F5, 0x639B, 0x646F, 0x6551, 0x65A7, 0x6606, 0x6635, 0x66F3, 0x6789, 0x67DD, 0x683C, 0x6877, 0x68CA, 0x68EF, 0x69A7,
    0x69CC, 0x6A22, 0x6A39, 0x6ADA, 0x6B59, 0x6C23, 0x6CB8, 0x6CCA, 0x6CE8, 0x6D33, 0x6D77, 0x6DC0, 0x6E5F, 0x6EDD, 0x6F02, 0x6F58, 0x7099, 0x71EC,
    0x72E0, 0x7344, 0x7384, 0x74CF, 0x7528, 0x7565, 0x757F, 0x75BE, 0x766C, 0x76BA, 0x7726, 0x77B6, 0x7834, 0x788D, 0x797F, 0x7A19, 0x7A93, 0x7ADA,
    0x7B7A, 0x7BAD, 0x7C40, 0x7CF8, 0x7D1C, 0x7D89, 0x7DD5, 0x7DE9, 0x7F4D, 0x7FE0, 0x805A, 0x8153, 0x8155, 0x81E3, 0x8209, 0x822C, 0x82E3, 0x8331,
    0x83F2, 0x848B, 0x8511, 0x856A, 0x85D5, 0x8667, 0x871C, 0x8766, 0x87F6, 0x88B1, 0x897E, 0x89E7, 0x8A0E, 0x8A62, 0x8ADC, 0x8B39, 0x8B92, 0x8CB0,
    0x8CDB, 0x8D8A, 0x8DFF, 0x8E8D, 0x8EDF, 0x8F9C, 0x900D, 0x907F, 0x91AF, 0x9214, 0x9306, 0x9356, 0x9477, 0x95C7, 0x9670, 0x96B2, 0x9752, 0x97B4,
    0x9817, 0x9909, 0x99B3, 0x99F8, 0x9AEB, 0x9B54, 0x9C0C, 0x9D3B, 0x9DB2, 0x9ECF,
};

/* 文字 `unit` の、(16, 4) に描いた DIB の全ての語の FNV-1a と、ABC の幅。 */
static void glyph(HDC dc, WCHAR unit) {
    DWORD widths[3] = {0xCCCCCCCCu, 0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD at, hash = 0x811C9DC5u;
    const DWORD *words = (const DWORD *)pixels;
    for (at = 0; at < WIDTH * HEIGHT; at++) {
        pixels[at] = 0;
    }
    GetCharABCWidthsFloatW(dc, unit, unit, widths);
    TextOutW(dc, 16, 4, &unit, 1);
    GdiFlush();
    for (at = 0; at < WIDTH * HEIGHT / 4; at++) {
        hash = (hash ^ words[at]) * 0x01000193u;
    }
    put("glyph.");
    put_hex(unit);
    put("=");
    put_hex(hash);
    put(" a=");
    put_hex(widths[0]);
    put(" b=");
    put_hex(widths[1]);
    put(" c=");
    put_hex(widths[2]);
    put("\r\n");
}

static void glyphs(HDC dc) {
    DWORD i, unit;
    for (i = 0; i < sizeof(runs) / sizeof(runs[0]); i++) {
        for (unit = runs[i][0]; unit <= runs[i][1]; unit++) {
            glyph(dc, (WCHAR)unit);
        }
    }
    for (i = 0; i < sizeof(units) / sizeof(units[0]); i++) {
        glyph(dc, units[i]);
    }
}

void entry(void) {
    BITMAPINFO256 *info = (BITMAPINFO256 *)bitmap_info;
    static const WCHAR latin[] = {'a', 0};
    static const WCHAR kanji[] = {0x6F22, 0x3042, 0};
    static const WCHAR texts[][4] = {{'W', '@', 'g', 'i'}, {'%', '8', '&', '|'}, {0x30A2, 0x30FC, 0, 0}, {0x3001, 0x300C, 0, 0},
                                     {0x9B31, 0x3093, 0, 0}, {0x2026, 0x3000, 0, 0}, {0xFF76, 0xFF9E, 0x5316, 0}};
    static const int counts[] = {4, 4, 2, 2, 2, 2, 3};
    static const char *const names[] = {"signs", "digits", "katakana", "marks", "dense", "dots", "mixed"};
    HGDIOBJ font;
    HBITMAP bitmap;
    HDC dc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("widefont: start\r\n");
    list(0x80, gothic, 1);
    list(0x88, gothic, 1);
    list(0x86, gothic, 1);
    list(0x00, gothic, 1);
    list(0x01, gothic, 0);
    list(0x80, gothic, 0);
    list(0x88, gothic, 0);
    list(0x86, gothic, 0);
    list(0x00, gothic, 0);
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
    draw(dc, "latin", 0, 0, latin, 1, 0);
    draw(dc, "latin_on_gray", 0, 0, latin, 1, 0x40);
    draw(dc, "moved", 5, 3, latin, 1, 0x40);
    draw(dc, "two", 0, 0, kanji, 2, 0);
    for (i = 0; i < sizeof(counts) / sizeof(counts[0]); i++) {
        draw(dc, names[i], 0, 0, texts[i], counts[i], 0);
    }
    glyphs(dc);
    put("widefont: exit\r\n");
    ExitProcess(42);
}
