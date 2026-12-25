/*
 * 書体の家族の列挙 (gdi32 の EnumFontFamiliesA)。体験版 f5b8 (Crowd) は EnumFontFamiliesA(DC, NULL, 呼び戻し, 0) で、
 * ラスタでもデバイスでもない、名前が @・$・& で始まらない書体の名前を集める。
 *
 * - 名前 NULL (家族ごとに一つ)、名前 "Arial" (その家族の全ての形)、無い名前、体験版 c02c の Inno Setup が書体の有無を
 *   確かめる "ＭＳ Ｐゴシック"・"Microsoft Sans Serif" とラスタの "MS Sans Serif"、途中で 0 を返して止める、0 と 1 の他の答え、
 *   メモリ DC と画面の DC の違い。呼び戻しが受ける ENUMLOGFONTA (LOGFONTA の名前の前の欄と名前・全体の名前・形の名前)、
 *   TEXTMETRICA の欄、TrueType なら NEWTEXTMETRICA の残り、FontType、lParam を書き、関数の答えと最後のエラーと呼んだ数を書く。
 * - 初めの行は GetACP。
 *
 * 各列挙の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef void *HDC;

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
    BYTE pitch_family;
    char face[32];
} LOG_FONT;

typedef struct {
    LOG_FONT font;
    char full[64];
    char style[32];
    char script[32];
} ENUM_LOG_FONT_EX;

typedef struct {
    LONG height;
    LONG ascent;
    LONG descent;
    LONG internal_leading;
    LONG external_leading;
    LONG ave_char_width;
    LONG max_char_width;
    LONG weight;
    LONG overhang;
    LONG digitize_x;
    LONG digitize_y;
    BYTE first;
    BYTE last;
    BYTE fallback;
    BYTE brk;
    BYTE italic;
    BYTE underlined;
    BYTE struck;
    BYTE pitch_family;
    BYTE charset;
    DWORD flags;
    UINT size_em;
    UINT cell_height;
    UINT avg_width;
    DWORD usb[4];
    DWORD csb[2];
} NEW_TEXT_METRIC_EX;

typedef int(CALLBACK *FONTENUMPROCA)(const ENUM_LOG_FONT_EX *, const NEW_TEXT_METRIC_EX *, DWORD, LPARAM);

IMPORT int WINAPI EnumFontFamiliesA(HANDLE dc, LPCSTR family, FONTENUMPROCA proc, LPARAM data);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT UINT WINAPI GetACP(void);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u
#define TRUETYPE_FONTTYPE 4u

static const char *label;
static int calls;
static int stop_after;
static int quiet;
static LPARAM expected;
static int answer_with;


/* 一つの行を貯めて一度に書く (書体ごとの行が多いので、WriteFile を行ごとに一度にする)。行は 1024 バイトより短い
 * (名前は 32・64・32・32 バイトの欄の中、語は 34 個)。 */
static char row[1024];
static DWORD row_len;

static void add(const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        row[row_len++] = text[i];
    }
}

static void add_hex(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    int shift;
    row[row_len++] = '0';
    row[row_len++] = 'x';
    for (shift = 28; shift >= 0; shift -= 4) {
        row[row_len++] = digits[(value >> shift) & 0xFu];
    }
}

static void flush(void) {
    DWORD written = 0;
    WriteFile(out, row, row_len, &written, NULL);
    row_len = 0;
}

static void text(const char *name, const char *value, int room) {
    int i;
    add(" ");
    add(name);
    add("=\"");
    for (i = 0; i < room && value[i] != 0; i++) {
        row[row_len++] = value[i];
    }
    add("\"");
}

static void word(DWORD value) {
    add(",");
    add_hex(value);
}

static int CALLBACK each(const ENUM_LOG_FONT_EX *font, const NEW_TEXT_METRIC_EX *metric, DWORD type, LPARAM data) {
    const LOG_FONT *lf = &font->font;
    calls++;
    if (!quiet) {
        add(label);
        add(".font type=");
        add_hex(type);
        add(" data=");
        add_hex(data == expected ? 1u : 0u);
        text("face", lf->face, 32);
        text("full", font->full, 64);
        text("style", font->style, 32);
        add(" lf=");
        add_hex((DWORD)lf->height);
        word((DWORD)lf->width);
        word((DWORD)lf->escapement);
        word((DWORD)lf->orientation);
        word((DWORD)lf->weight);
        word(lf->italic | (lf->underline << 8) | (lf->strike << 16) | ((DWORD)lf->charset << 24));
        word(lf->out_precision | (lf->clip_precision << 8) | (lf->quality << 16) | ((DWORD)lf->pitch_family << 24));
        add(" tm=");
        add_hex((DWORD)metric->height);
        word((DWORD)metric->ascent);
        word((DWORD)metric->descent);
        word((DWORD)metric->internal_leading);
        word((DWORD)metric->external_leading);
        word((DWORD)metric->ave_char_width);
        word((DWORD)metric->max_char_width);
        word((DWORD)metric->weight);
        word((DWORD)metric->overhang);
        word((DWORD)metric->digitize_x);
        word((DWORD)metric->digitize_y);
        word(metric->first | (metric->last << 8) | (metric->fallback << 16) | ((DWORD)metric->brk << 24));
        word(metric->italic | (metric->underlined << 8) | (metric->struck << 16) | ((DWORD)metric->pitch_family << 24));
        word(metric->charset);
        if (type & TRUETYPE_FONTTYPE) {
            add(" ntm=");
            add_hex(metric->flags);
            word(metric->size_em);
            word(metric->cell_height);
            word(metric->avg_width);
        }
        add("\r\n");
        flush();
    }
    return calls == stop_after ? 0 : answer_with;
}

static void enumerate(const char *name, HANDLE dc, const char *family, int stop, int hush) {
    int result;
    label = name;
    calls = 0;
    stop_after = stop;
    quiet = hush;
    expected = 0x5A5A1234;
    SetLastError(MARK);
    result = EnumFontFamiliesA(dc, family, each, expected);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put(" calls=");
    put_hex((DWORD)calls);
    put("\r\n");
}

/* "ＭＳ Ｐゴシック" (CP932) */
static const char PGOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";

void entry(void) {
    HANDLE memory;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontfam: start\r\n");
    put("acp=");
    put_hex(GetACP());
    put("\r\n");
    memory = CreateCompatibleDC(NULL);
    screen = GetDC(NULL);
    answer_with = 1;
    enumerate("all", memory, NULL, -1, 0);
    enumerate("empty", memory, "", -1, 0);
    enumerate("arial", memory, "Arial", -1, 0);
    enumerate("upper", memory, "ARIAL", -1, 1);
    enumerate("missing", memory, "No Such Font", -1, 0);
    enumerate("pgothic", memory, PGOTHIC, -1, 0);
    enumerate("microsoft", memory, "Microsoft Sans Serif", -1, 0);
    enumerate("raster", memory, "MS Sans Serif", -1, 0);
    enumerate("screen.pgothic", screen, PGOTHIC, -1, 1);
    enumerate("stop.first", memory, NULL, 1, 1);
    enumerate("stop.third", memory, NULL, 3, 1);
    enumerate("screen.all", screen, NULL, -1, 1);
    answer_with = 5;
    enumerate("answer.five", memory, "Arial", -1, 1);
    answer_with = 1;
    ReleaseDC(NULL, screen);
    DeleteDC(memory);
    put("fontfam: exit\r\n");
    ExitProcess(42);
}
