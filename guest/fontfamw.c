/*
 * 書体の家族の列挙の W の二つの関数 (EnumFontFamiliesW と EnumFontsW)。
 *
 * - 名前 NULL (家族ごとに一つ)、空の名前、"Arial" (その家族の全ての形)、無い名前で、呼び戻しの受ける ENUMLOGFONTW
 *   (LOGFONTW の名前の前の欄と名前・全体の名前・形の名前)、NEWTEXTMETRICW (TrueType でなければ TEXTMETRICW)、FontType、lParam を書く。
 * - 途中で 0 を返して止める、0 と 1 の他の答え、名前の大文字と小文字、画面の DC、DC でないハンドルは、答えと最後のエラーと呼んだ数を書く。
 * - EnumFontsW は、名前 NULL なら同じ欄を全て書き、他の名前は受けた値を全て混ぜた値が EnumFontFamiliesW と同じかを書く。
 *
 * 名前の ASCII でない単位は \xxxx と書く。
 */
#include "gdi.h"
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    LONG lead[7];
    WCHAR face[32];
    WCHAR full[64];
    WCHAR style[32];
} ENUM_LOG_FONT_W;

typedef int(CALLBACK *FONTENUMPROCW)(const ENUM_LOG_FONT_W *, const DWORD *, DWORD, LPARAM);
typedef int(WINAPI *Walk)(HDC, const WCHAR *, FONTENUMPROCW, LPARAM);

IMPORT int WINAPI EnumFontFamiliesW(HDC dc, const WCHAR *family, FONTENUMPROCW proc, LPARAM data);
IMPORT int WINAPI EnumFontsW(HDC dc, const WCHAR *family, FONTENUMPROCW proc, LPARAM data);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT UINT WINAPI GetACP(void);

#define MARK 1234u
#define EXPECTED 0x5A5A1234
#define TRUETYPE_FONTTYPE 4u

static const char *label;
static int calls, stop_after, quiet, answer_with;
static DWORD mixed;
static char row[2048];
static DWORD row_len;

static void add(const char *text) {
    while (*text != 0) {
        row[row_len++] = *text++;
    }
}

static void add_digits(DWORD value, int count) {
    static const char digits[] = "0123456789abcdef";
    int shift;
    for (shift = count * 4 - 4; shift >= 0; shift -= 4) {
        row[row_len++] = digits[(value >> shift) & 0xFu];
    }
}

static void add_words(const char *name, const DWORD *words, int count) {
    int i;
    add(name);
    for (i = 0; i < count; i++) {
        add(i ? ",0x" : "0x");
        add_digits(words[i], 8);
    }
}

static void add_name(const char *name, const WCHAR *value, int room) {
    int i;
    add(name);
    for (i = 0; i < room && value[i] != 0; i++) {
        if (value[i] >= 0x20 && value[i] < 0x7F && value[i] != '"' && value[i] != '\\') {
            row[row_len++] = (char)value[i];
        } else {
            row[row_len++] = '\\';
            add_digits(value[i], 4);
        }
    }
    add("\"");
}

static void mix(const void *data, DWORD count) {
    const DWORD *at = data;
    DWORD i;
    for (i = 0; i < count; i++) {
        mixed = (mixed ^ at[i]) * 0x01000193u;
    }
}

static int CALLBACK each(const ENUM_LOG_FONT_W *font, const DWORD *metric, DWORD type, LPARAM data) {
    const int metrics = type & TRUETYPE_FONTTYPE ? 19 : 15;
    const DWORD passed = data == EXPECTED;
    DWORD written;
    calls++;
    mix(font->lead, 7);
    mix(metric, (DWORD)metrics);
    mix(&type, 1);
    if (!quiet) {
        row_len = 0;
        add(label);
        add_words(".font type=", &type, 1);
        add_words(" data=", &passed, 1);
        add_name(" face=\"", font->face, 32);
        add_name(" full=\"", font->full, 64);
        add_name(" style=\"", font->style, 32);
        add_words(" lf=", (const DWORD *)font->lead, 7);
        add_words(" tm=", metric, metrics);
        add("\r\n");
        WriteFile(out, row, row_len, &written, NULL);
    }
    return calls == stop_after ? 0 : answer_with;
}

static DWORD enumerate(const char *name, Walk walk, HDC dc, const WCHAR *family, int stop, int hush) {
    int result;
    label = name;
    calls = 0;
    mixed = 0x811C9DC5u;
    stop_after = stop;
    quiet = hush;
    SetLastError(MARK);
    result = walk(dc, family, each, EXPECTED);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put(" calls=");
    put_hex((DWORD)calls);
    put("\r\n");
    return mixed;
}

void entry(void) {
    static const WCHAR empty[] = {0}, arial[] = {'A', 'r', 'i', 'a', 'l', 0}, upper[] = {'A', 'R', 'I', 'A', 'L', 0}, missing[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', ' ', 'F', 'o', 'n', 't', 0};
    static const struct { const char *name; const char *fonts; const WCHAR *family; } asked[] = {
        {"all", "fonts.all", NULL}, {"empty", "fonts.empty", empty}, {"arial", "fonts.arial", arial}, {"missing", "fonts.missing", missing},
    };
    const HDC memory = CreateCompatibleDC(NULL), screen = GetDC(NULL);
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontfamw: start\r\nacp=");
    put_hex(GetACP());
    put("\r\n");
    answer_with = 1;
    for (i = 0; i < 4; i++) {
        const DWORD families = enumerate(asked[i].name, EnumFontFamiliesW, memory, asked[i].family, -1, 0);
        const DWORD fonts = enumerate(asked[i].fonts, EnumFontsW, memory, asked[i].family, -1, asked[i].family != NULL);
        put("fontfamw: ");
        put(families == fonts ? "same\r\n" : "different\r\n");
    }
    enumerate("upper", EnumFontFamiliesW, memory, upper, -1, 1);
    enumerate("stop.first", EnumFontFamiliesW, memory, NULL, 1, 1);
    enumerate("stop.third", EnumFontFamiliesW, memory, NULL, 3, 1);
    enumerate("fonts.stop.third", EnumFontsW, memory, NULL, 3, 1);
    enumerate("screen.all", EnumFontFamiliesW, screen, NULL, -1, 1);
    answer_with = 5;
    enumerate("answer.five", EnumFontFamiliesW, memory, arial, -1, 1);
    answer_with = 1;
    enumerate("null.dc", EnumFontFamiliesW, NULL, arial, -1, 1);
    enumerate("other.dc", EnumFontFamiliesW, (HDC)GetStockObject(WHITE_BRUSH), arial, -1, 1);
    enumerate("fonts.null.dc", EnumFontsW, NULL, arial, -1, 1);
    ReleaseDC(NULL, screen);
    DeleteDC(memory);
    put("fontfamw: exit\r\n");
    ExitProcess(42);
}
