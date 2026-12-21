/*
 * ファイルのフォントの縦断シナリオ (gdi32 の AddFontResourceExW・RemoveFontResourceExW・GetTextMetricsW・
 * GetGlyphOutlineW、日本語版 Windows の 932 で測る)。体験版 9e38 は自分のフォルダーの bsxx.ttf (OS/2 の
 * ulCodePageRange1 に JIS のある glyf の小さいフォント) を AddFontResourceExW(L"bsxx.ttf", FR_PRIVATE, NULL) で
 * 登録し、LOGFONTW (高さ -19・太さ 0・SHIFTJIS_CHARSET・精度 7・FIXED_PITCH・名前 "bsxx") と
 * ＭＳ ゴシック (太さ 400) のフォントを作って GetTextMetricsW を呼ぶ。
 *
 * 同じ形の自前のフォント (kzfont.h、JIS のある glyf のフォント) をカレントディレクトリの kzfont.ttf に書いてから:
 * - 登録 (FR_PRIVATE) の答えと最後のエラー。
 * - 両方のフォントを選んで GetTextFaceA の答えとバイト、GetTextMetricsW の 60 バイト (先に 0xEE で埋める)。
 * - 文字ごとに GetGlyphOutlineW の GGO_METRICS (0)・GGO_BITMAP (1)・GGO_GRAY8_BITMAP (6) を単位行列で、
 *   バッファ無しの答え (必要な大きさ) と GLYPHMETRICS、バッファありの答えとビットマップのバイト。
 * - 外す (2 回) の答えと最後のエラー。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

typedef struct {
    LONG height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family;
    WCHAR face[32];
} LOGFONTW;

typedef struct {
    WORD fract;
    short value;
} FIXED;

typedef struct {
    FIXED m11, m12, m21, m22;
} MAT2;

typedef struct {
    UINT black_x, black_y;
    LONG origin_x, origin_y;
    short inc_x, inc_y;
} GLYPHMETRICS;

IMPORT int WINAPI AddFontResourceExW(const WCHAR *name, DWORD flags, void *reserved);
IMPORT BOOL WINAPI RemoveFontResourceExW(const WCHAR *name, DWORD flags, void *reserved);
IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LOGFONTW *font);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *out);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *buffer, const MAT2 *mat);

#define MARK 1234u
#define FR_PRIVATE 0x10u

static unsigned char bits[4096];
static unsigned char metrics[64];
static char face[64];

static void put_byte(unsigned value) {
    char digits[3];
    unsigned high = (value >> 4) & 0xFu;
    unsigned low = value & 0xFu;
    digits[0] = (char)(high < 10 ? '0' + high : 'a' + (high - 10));
    digits[1] = (char)(low < 10 ? '0' + low : 'a' + (low - 10));
    digits[2] = 0;
    put(digits);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void write_font(void) {
    DWORD written = 0;
    HANDLE file = CreateFileA("kzfont.ttf", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, FONT_OS2, (DWORD)sizeof(FONT_OS2), &written, NULL);
    CloseHandle(file);
    line("written", written);
}

static void glyph(HDC dc, UINT ch, UINT format) {
    static const MAT2 identity = { { 0, 1 }, { 0, 0 }, { 0, 0 }, { 0, 1 } };
    GLYPHMETRICS gm;
    DWORD need;
    DWORD got;
    DWORD i;
    gm.black_x = 0xEEEEEEEEu;
    gm.black_y = 0xEEEEEEEEu;
    gm.origin_x = (LONG)0xEEEEEEEEu;
    gm.origin_y = (LONG)0xEEEEEEEEu;
    gm.inc_x = (short)0xEEEE;
    gm.inc_y = (short)0xEEEE;
    SetLastError(MARK);
    need = GetGlyphOutlineW(dc, ch, format, &gm, 0, NULL, &identity);
    put("  ch=");
    put_hex(ch);
    put(" format=");
    put_hex(format);
    put(" need=");
    put_hex(need);
    put(" error=");
    put_hex(GetLastError());
    put(" gm: ");
    put_hex(gm.black_x);
    put(" ");
    put_hex(gm.black_y);
    put(" ");
    put_hex((DWORD)gm.origin_x);
    put(" ");
    put_hex((DWORD)gm.origin_y);
    put(" ");
    put_hex((DWORD)(unsigned short)gm.inc_x);
    put(" ");
    put_hex((DWORD)(unsigned short)gm.inc_y);
    put("\r\n");
    if (format == 0 || need == 0xFFFFFFFFu || need == 0 || need > sizeof(bits)) {
        return;
    }
    for (i = 0; i < sizeof(bits); i++) {
        bits[i] = 0xEE;
    }
    SetLastError(MARK);
    got = GetGlyphOutlineW(dc, ch, format, &gm, (DWORD)sizeof(bits), bits, &identity);
    put("    got=");
    put_hex(got);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < need; i++) {
        if (i % 32 == 0) {
            put("\r\n    ");
        }
        put_byte(bits[i]);
    }
    put("\r\n");
}

static void measure(HDC dc, const char *name, const LOGFONTW *logfont, const UINT *chars, int count) {
    HGDIOBJ font;
    HGDIOBJ old;
    int got;
    int i;
    SetLastError(MARK);
    font = CreateFontIndirectW(logfont);
    put(name);
    put(" ok=");
    put_hex(font != NULL);
    put("\r\n");
    if (font == NULL) {
        return;
    }
    old = SelectObject(dc, font);
    for (i = 0; i < 64; i++) {
        metrics[i] = 0xEE;
        face[i] = (char)0xEE;
    }
    SetLastError(MARK);
    got = GetTextFaceA(dc, 64, face);
    put("  textface=");
    put_hex((DWORD)got);
    put(" bytes:");
    for (i = 0; i < 64 && face[i] != 0; i++) {
        put(" ");
        put_byte((unsigned char)face[i]);
    }
    put("\r\n");
    SetLastError(MARK);
    got = GetTextMetricsW(dc, metrics);
    put("  metrics=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" bytes:");
    for (i = 0; i < 64; i++) {
        if (i % 4 == 0) {
            put(" ");
        }
        put_byte(metrics[i]);
    }
    put("\r\n");
    for (i = 0; i < count; i++) {
        glyph(dc, chars[i], 0);
        glyph(dc, chars[i], 1);
        glyph(dc, chars[i], 6);
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

static void base(LOGFONTW *font, LONG weight, const WCHAR *name) {
    int i;
    font->height = -19;
    font->width = 0;
    font->escapement = 0;
    font->orientation = 0;
    font->weight = weight;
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
    for (i = 0; i < 31 && name[i] != 0; i++) {
        font->face[i] = name[i];
    }
}

void entry(void) {
    static const WCHAR file[] = { 'k', 'z', 'f', 'o', 'n', 't', '.', 't', 't', 'f', 0 };
    static const WCHAR gothic[] = { 0xFF2D, 0xFF33, 0x0020, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0 };
    static const WCHAR kz[] = { 'K', 'i', 'k', 'i', 'z', 'a', 'k', 'e', ' ', '7', 'e', '4', '7', '1', '0', '0', '0', 0 };
    static const UINT gothic_chars[] = { 0x41, 0x20, 0x3042, 0x6F22 };
    static const UINT kz_chars[] = { 0x41, 0x20, 0x3042, 0xFF6B, 0x266A };
    LOGFONTW font;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontfilew: start\r\n");
    write_font();
    SetLastError(MARK);
    answer("add", (DWORD)AddFontResourceExW(file, FR_PRIVATE, NULL));
    dc = CreateCompatibleDC(NULL);
    base(&font, 400, gothic);
    measure(dc, "gothic", &font, gothic_chars, 4);
    base(&font, 0, kz);
    measure(dc, "kz", &font, kz_chars, 5);
    DeleteDC(dc);
    SetLastError(MARK);
    answer("remove", (DWORD)RemoveFontResourceExW(file, FR_PRIVATE, NULL));
    SetLastError(MARK);
    answer("remove.again", (DWORD)RemoveFontResourceExW(file, FR_PRIVATE, NULL));
    DeleteFileA("kzfont.ttf");
    put("fontfilew: end\r\n");
    ExitProcess(42);
}
