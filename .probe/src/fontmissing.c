/*
 * 機械に無い書体の名前で頼んだフォントの代わりの書体。体験版 9ecf の吉里吉里は、起動の画面の字を ＭＳ 明朝 (高さ -24、SHIFTJIS_CHARSET、
 * 太さ 700 と 400) で描く。msgothic.ttc の三つの面はあり msmincho.ttc は無い Windows で、GDI がどの面を選ぶかを測る。
 *
 * 名前は CreateFontIndirectW に UTF-16 で渡すので、既定のコードページに依らない。選ばれた面は GetTextFaceA の名前・TEXTMETRICA・
 * GetOutlineTextMetricsA の大きさ・文字の幅・GGO_GRAY8_BITMAP の形で見分ける。
 */
#include "out.h"
#include "gdi.h"

typedef unsigned short WCHAR;

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    BYTE italic;
    BYTE underline;
    BYTE strike;
    BYTE charset;
    BYTE out_precision;
    BYTE clip_precision;
    BYTE quality;
    BYTE pitch_and_family;
    WCHAR face[32];
} LOGFONTW;

typedef struct {
    LONG longs[11];
    BYTE bytes[9];
    BYTE padding[3];
} TEXTMETRICA;

typedef struct {
    UINT box_x;
    UINT box_y;
    POINT origin;
    short inc_x;
    short inc_y;
} GLYPHMETRICS;

IMPORT HGDIOBJ WINAPI CreateFontIndirectW(const LOGFONTW *font);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *name);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, TEXTMETRICA *metrics);
IMPORT UINT WINAPI GetOutlineTextMetricsA(HDC dc, UINT size, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int len, void *size);
IMPORT DWORD WINAPI GetGlyphOutlineW(HDC dc, UINT ch, UINT format, GLYPHMETRICS *metrics, DWORD size, void *buffer,
                                     const DWORD *matrix);

#define MARK 1234u
#define GGO_GRAY8_BITMAP 6u
#define SHIFTJIS_CHARSET 0x80

/* MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。 */
static const DWORD IDENTITY[4] = {0x00010000u, 0, 0, 0x00010000u};

static BYTE buffer[8192];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_error(void) {
    put_value(" error", GetLastError());
}

/* バイトの列の FNV-1a。 */
static DWORD hash(const BYTE *bytes, DWORD len) {
    DWORD value = 0x811C9DC5u;
    DWORD i;
    for (i = 0; i < len; i++) {
        value = (value ^ bytes[i]) * 0x01000193u;
    }
    return value;
}

static void glyph(HDC dc, WCHAR ch) {
    DWORD size[2] = {0, 0};
    GLYPHMETRICS metrics;
    DWORD need;
    BOOL ok;
    SetLastError(MARK);
    ok = GetTextExtentPoint32W(dc, &ch, 1, size);
    put_value("  char", ch);
    put_value(" extent", (DWORD)ok);
    put_error();
    put_value(" cx", size[0]);
    put_value(" cy", size[1]);
    metrics.box_x = metrics.box_y = 0;
    metrics.origin.x = metrics.origin.y = 0;
    metrics.inc_x = metrics.inc_y = 0;
    SetLastError(MARK);
    need = GetGlyphOutlineW(dc, ch, GGO_GRAY8_BITMAP, &metrics, sizeof buffer, buffer, IDENTITY);
    put_value(" need", need);
    put_error();
    put_value(" box", metrics.box_x);
    put(",");
    put_hex(metrics.box_y);
    put_value(" origin", (DWORD)metrics.origin.x);
    put(",");
    put_hex((DWORD)metrics.origin.y);
    put_value(" inc", (DWORD)(LONG)metrics.inc_x);
    put_value(" hash", need <= sizeof buffer ? hash(buffer, need) : 0);
    put("\r\n");
}

static void font(HDC dc, const char *label, const WCHAR *name, int height, int weight, int charset, int pitch) {
    static const WCHAR some[] = {'s', 'W', 'i', 0x3042, 0x65E5, 0xFF71};
    LOGFONTW logical = {0};
    TEXTMETRICA metrics;
    char face[64];
    HGDIOBJ handle;
    HGDIOBJ old;
    int len;
    int i;
    logical.height = height;
    logical.weight = weight;
    logical.charset = (BYTE)charset;
    logical.pitch_and_family = (BYTE)pitch;
    for (i = 0; name[i] != 0; i++) {
        logical.face[i] = name[i];
    }
    handle = CreateFontIndirectW(&logical);
    old = SelectObject(dc, handle);
    put(label);
    put_value(" height", (DWORD)height);
    put_value(" weight", (DWORD)weight);
    put_value(" charset", (DWORD)charset);
    put_value(" pitch", (DWORD)pitch);
    put("\r\n");
    SetLastError(MARK);
    len = GetTextFaceA(dc, sizeof face, face);
    put_value("  face", (DWORD)len);
    put_error();
    put(" [");
    for (i = 0; i < len && face[i] != 0; i++) {
        put_hex((BYTE)face[i]);
        put(" ");
    }
    put("]\r\n");
    SetLastError(MARK);
    put_value("  metrics", (DWORD)GetTextMetricsA(dc, &metrics));
    put_error();
    for (i = 0; i < 11; i++) {
        put(" ");
        put_hex((DWORD)metrics.longs[i]);
    }
    for (i = 0; i < 9; i++) {
        put(" ");
        put_hex(metrics.bytes[i]);
    }
    put("\r\n");
    SetLastError(MARK);
    len = (int)GetOutlineTextMetricsA(dc, 0, NULL);
    put_value("  outline", (DWORD)len);
    put_error();
    put("\r\n");
    for (i = 0; i < (int)(sizeof some / sizeof some[0]); i++) {
        glyph(dc, some[i]);
    }
    SelectObject(dc, old);
    DeleteObject(handle);
}

void entry(void) {
    static const WCHAR gothic[] = {0xFF2D, 0xFF33, 0x3000, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
    static const WCHAR gothic_ascii_space[] = {0xFF2D, 0xFF33, 0x20, 0x30B4, 0x30B7, 0x30C3, 0x30AF, 0};
    static const WCHAR mincho[] = {0xFF2D, 0xFF33, 0x20, 0x660E, 0x671D, 0};
    static const WCHAR pmincho[] = {0xFF2D, 0xFF33, 0x20, 0xFF30, 0x660E, 0x671D, 0};
    static const WCHAR english[] = {'M', 'S', ' ', 'M', 'i', 'n', 'c', 'h', 'o', 0};
    static const WCHAR unknown[] = {'S', 'a', 'k', 'e', ' ', 'N', 'o', ' ', 'F', 'o', 'n', 't', 0};
    static const WCHAR empty[] = {0};
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontmissing: start\r\n");
    dc = CreateCompatibleDC(NULL);
    font(dc, "gothic", gothic_ascii_space, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "gothic.wide_space", gothic, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "mincho", mincho, -24, 700, SHIFTJIS_CHARSET, 0);
    font(dc, "mincho", mincho, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "mincho.fixed", mincho, -24, 400, SHIFTJIS_CHARSET, 1);
    font(dc, "mincho.variable", mincho, -24, 400, SHIFTJIS_CHARSET, 2);
    font(dc, "mincho.roman", mincho, -24, 400, SHIFTJIS_CHARSET, 0x10);
    font(dc, "mincho.small", mincho, -12, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "mincho.ansi", mincho, -24, 400, 0, 0);
    font(dc, "mincho.default", mincho, -24, 400, 1, 0);
    font(dc, "pmincho", pmincho, -24, 700, SHIFTJIS_CHARSET, 0);
    font(dc, "pmincho", pmincho, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "english", english, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "unknown", unknown, -24, 400, SHIFTJIS_CHARSET, 0);
    font(dc, "unknown.fixed", unknown, -24, 400, SHIFTJIS_CHARSET, 1);
    font(dc, "empty", empty, -24, 400, SHIFTJIS_CHARSET, 0);
    DeleteDC(dc);
    put("fontmissing: end\r\n");
    ExitProcess(42);
}
