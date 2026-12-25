/*
 * 字の前後の隙間 (ABC) の測り方が、書体を選んだ後に選んだ面の順でどう残るかを読むゲスト。
 *
 * 手順の一文字ずつが一つの操作: `m` は測る、`1` `4` `8` `6` `2` `3` は 1・4・8・16・24・32 ビットの面を選ぶ、`0` は始めの面に戻す、
 * `r` は書体を外して選び直す、`R` は同じ書体をもう一度選ぶ、`o` は他の DC で測る、`e` は文字列の寸法を読む、`t` は一文字描く、
 * `s` は状態を積む、`p` は積んだ状態に戻す、`n` は同じ形の新しい書体を選ぶ、`N` は同じ形の他の書体を選ぶ (元の書体は消さない)。
 * 他の大文字は書体を読む関数を一つ呼ぶ (`used` を見よ)。`E` は ASCII でない字の寸法を読む。`e` の ASCII の字は、幅を一度読んだ後は
 * プロセスの中に覚えた幅で答える回と書体を使って測る回があり、使った跡が走るたびに変わるので、二度目からは `E` で読む (docs/measured/gdi32.md)。
 */
#include "textout.h"
#include "number.h"

IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, void *size);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int saved);

IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *out);
IMPORT int WINAPI GetTextCharsetInfo(HDC dc, void *out, DWORD flags);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthFloatA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthFloatW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *out);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *out);
IMPORT UINT WINAPI GetOutlineTextMetricsA(HDC dc, UINT size, void *out);
IMPORT DWORD WINAPI GetGlyphOutlineA(HDC dc, UINT code, UINT format, void *metrics, DWORD size, void *out, const void *matrix);
IMPORT BOOL WINAPI GetCharWidth32W(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthI(HDC dc, UINT first, UINT count, const WORD *glyphs, void *out);
IMPORT DWORD WINAPI GetFontData(HDC dc, DWORD table, DWORD offset, void *out, DWORD size);
IMPORT int WINAPI GetTextCharset(HDC dc);
IMPORT DWORD WINAPI GetKerningPairsA(HDC dc, DWORD count, void *out);
IMPORT DWORD WINAPI GetFontLanguageInfo(HDC dc);
IMPORT BOOL WINAPI GetTextExtentExPointW(HDC dc, const WCHAR *text, int count, int limit, int *fit, int *places, void *size);
IMPORT DWORD WINAPI GetFontUnicodeRanges(HDC dc, void *out);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int count, void *size);

struct tried {
    const char *title;
    const char *face;
    DWORD quality;
};

static HGDIOBJ surfaces[7];
/* 測る書体と同じ形の、もう一つの書体。 */
static HGDIOBJ spare;

static void sides(HDC from) {
    static const WCHAR letters[] = {'A', 'j', '(', 0};
    int i;
    for (i = 0; letters[i] != 0; i++) {
        int abc[3] = {-99, -99, -99};
        put(GetCharABCWidthsW(from, letters[i], letters[i], abc) ? " " : " x");
        number(abc[0]);
        put(",");
        number(abc[1]);
        put(",");
        number(abc[2]);
    }
    put(" |");
}

static HGDIOBJ made(const struct tried *font) {
    return CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, font->quality, 0, font->face);
}

/* 書体を読む関数を一つ呼ぶ。答えは他のゲストが読む。 */
static void used(char what, const struct tried *font) {
    static const WCHAR letter[] = {'A', 0};
    /* 登録した書体の持つ ASCII でない字は仮名、機械の書体はギリシャ文字で読む。 */
    const WCHAR beyond[] = {font->face[0] == 'M' ? 0x391 : 0x3042, 0};
    static const DWORD identity[] = {0x10000, 0, 0, 0x10000};
    static DWORD room[256];
    WORD glyph = 36;
    int fit;
    switch (what) {
    case 'A':
        GetTextMetricsA(dc, room);
        break;
    case 'B':
        GetTextFaceA(dc, 64, (char *)room);
        break;
    case 'C':
        GetGlyphIndicesW(dc, letter, 1, &glyph, 0);
        break;
    case 'D':
        GetOutlineTextMetricsA(dc, sizeof room, room);
        break;
    case 'E':
        GetTextExtentPoint32W(dc, beyond, 1, room);
        break;
    case 'F':
        GetCharWidth32W(dc, 'A', 'A', room);
        break;
    case 'G':
        GetCharWidthI(dc, 0, 1, &glyph, room);
        break;
    case 'H':
        GetFontData(dc, 0x64616568, 0, room, 54);
        break;
    case 'I':
        GetTextCharset(dc);
        break;
    case 'J':
        GetKerningPairsA(dc, 0, NULL);
        break;
    case 'K':
        GetFontLanguageInfo(dc);
        break;
    case 'L':
        GetTextExtentExPointW(dc, letter, 1, 0, &fit, NULL, room);
        break;
    case 'M':
        GetFontUnicodeRanges(dc, NULL);
        break;
    case 'O':
        ExtTextOutW(dc, 0, 0, 0, NULL, letter, 0, NULL);
        break;
    case 'P':
        GetTextExtentPoint32W(dc, letter, 0, room);
        break;
    case 'Q':
        GetTextExtentPoint32A(dc, "A", 1, room);
        break;
    case 'S':
        GetGlyphOutlineA(dc, 'A', 1, room, 0, NULL, identity);
        break;
    case 'T':
        ExtTextOutA(dc, 0, 0, 0, NULL, "A", 1, NULL);
        break;
    case 'V':
        GetCharWidth32A(dc, 'A', 'A', room);
        break;
    case 'W':
        GetCharWidthFloatA(dc, 'A', 'A', room);
        break;
    case 'X':
        GetCharWidthFloatW(dc, 'A', 'A', room);
        break;
    case 'Y':
        GetTextMetricsW(dc, room);
        break;
    case 'Z':
        GetTextCharsetInfo(dc, room, 0);
        break;
    default:
        TextOutW(dc, 0, 0, letter, 1);
        break;
    }
}

static void step(char what, const struct tried *font, HGDIOBJ *held, HGDIOBJ stock) {
    static const char DEPTHS[] = "0148623";
    static const WCHAR letter[] = {'A', 0};
    LONG size[2];
    HDC other;
    HGDIOBJ old;
    int i;
    for (i = 0; DEPTHS[i] != 0; i++) {
        if (DEPTHS[i] == what) {
            SelectObject(dc, surfaces[i]);
            return;
        }
    }
    if (what >= 'A' && what <= 'Z' && what != 'R' && what != 'N') {
        used(what, font);
        return;
    }
    switch (what) {
    case 'm':
        sides(dc);
        break;
    case 'r':
        SelectObject(dc, stock);
        SelectObject(dc, *held);
        break;
    case 'R':
        SelectObject(dc, *held);
        break;
    case 'n':
        *held = made(font);
        DeleteObject(SelectObject(dc, *held));
        break;
    case 'N':
        SelectObject(dc, spare);
        break;
    case 'o':
        other = CreateCompatibleDC(NULL);
        old = SelectObject(other, *held);
        sides(other);
        SelectObject(other, old);
        DeleteDC(other);
        break;
    case 'e':
        GetTextExtentPoint32W(dc, letter, 1, size);
        break;
    case 't':
        ExtTextOutW(dc, 0, 0, 0, NULL, letter, 1, NULL);
        break;
    case 's':
        SaveDC(dc);
        break;
    default:
        RestoreDC(dc, -1);
        break;
    }
}

/* 文字を描く手があるか。 */
static BOOL draws(const char *steps) {
    for (; *steps != 0; steps++) {
        if (*steps == 't' || *steps == 'T' || *steps == 'U') {
            return TRUE;
        }
    }
    return FALSE;
}

static void tried(const struct tried *font) {
    static const char *const STEPS[] = {
        "m", "1m", "4m", "8m", "6m", "2m", "3m", "1m0m", "8m0m", "4m1m8m", "30m", "3e0m", "3t0m", "3m0m", "3m0m0m", "3m0rm", "3m0Rm", "3m0nm", "3mo", "3mom", "3m0mom", "m3m1m", "m3mr1m", "m3om", "3m1m", "3m1rm", "3m8rm", "3m4rm", "s3mpm", "3ms0mpm", "3m0smpm",
        "sN3mpm", "3msNp0m", "3msN0mpm",
        "3A0m", "3B0m", "3C0m", "3D0m", "3F0m", "3G0m", "3H0m", "3I0m", "3J0m", "3K0m", "3L0m", "3M0m", "3O0m", "3P0m", "3Q0m", "3S0m", "3T0m", "3U0m", "3V0m", "3W0m", "3X0m", "3Y0m", "3Z0m",
        "3E0m", "E3E0m", "F3F0m", "e3Q0m", "Q3Q0m", "V3V0m", "e3L0m", "L3L0m", "C3C0m", "e3t0m", "t3t0m", "m3E0m",
    };
    DWORD i;
    int k;
    put("# ");
    put(font->title);
    put("\r\n");
    spare = made(font);
    for (i = 0; i < sizeof STEPS / sizeof STEPS[0]; i++) {
        HGDIOBJ held, stock;
        /* GetOutlineTextMetricsA と GetFontLanguageInfo は、機械の書体の既定の品質で読む。 */
        if ((STEPS[i][1] == 'D' || STEPS[i][1] == 'K') && (font->quality != 0 || font->face[0] != 'M')) {
            continue;
        }
        /* GetTextMetricsW は機械の書体で読む。 */
        if (STEPS[i][1] == 'Y' && font->face[0] != 'M') {
            continue;
        }
        /* 機械の書体は既定の品質で描く。 */
        if (font->quality != 0 && draws(STEPS[i])) {
            continue;
        }
        held = made(font);
        dc = CreateCompatibleDC(NULL);
        stock = SelectObject(dc, held);
        surfaces[0] = GetCurrentObject(dc, 7);
        put(STEPS[i]);
        put(":");
        for (k = 0; STEPS[i][k] != 0; k++) {
            step(STEPS[i][k], font, &held, stock);
        }
        put("\r\n");
        SelectObject(dc, stock);
        SelectObject(dc, surfaces[0]);
        DeleteDC(dc);
        DeleteObject(held);
    }
    DeleteObject(spare);
}

void entry(void) {
    static const WORD BITS[] = {0, 1, 4, 8, 16, 24, 32};
    static const struct tried FONTS[] = {
        {"memory", "Kikizake 7e471000", 0}, {"pgothic", "MS PGothic", 0}, {"pgothic.gray", "MS PGothic", 4}, {"pgothic.plain", "MS PGothic", 3},
    };
    static struct { BITMAPINFOHEADER header; DWORD colors[256]; } info;
    void *memory;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    info.header.size = 40;
    info.header.width = 16;
    info.header.height = -16;
    info.header.planes = 1;
    for (i = 1; i < 7; i++) {
        info.header.bit_count = BITS[i];
        surfaces[i] = CreateDIBSection(dc, &info.header, DIB_RGB_COLORS, &memory, NULL, 0);
    }
    for (i = 0; i < sizeof FONTS / sizeof FONTS[0]; i++) {
        tried(&FONTS[i]);
    }
    ExitProcess(42);
}
