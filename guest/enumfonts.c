/*
 * gdi32 の EnumFontsA を EnumFontFamiliesA と突き合わせるゲスト。吉里吉里は画面の DC と名前 NULL の EnumFontsA で
 * 使える書体の名前を集める。
 *
 * 同じ名前で EnumFontFamiliesA が渡す LOGFONTA・全体の名前・形の名前・TEXTMETRICA (NEWTEXTMETRICA)・FontType を順に
 * 覚え、EnumFontsA が渡すものと比べる。数、関数の答え、最後のエラー、初めの違いを書く。初めの行は GetACP。
 */
#include "out.h"
#include "gdi.h"

typedef int(CALLBACK *FONTPROC)(const BYTE *font, const BYTE *metric, DWORD type, LPARAM data);

IMPORT int WINAPI EnumFontsA(HDC dc, LPCSTR family, FONTPROC proc, LPARAM data);
IMPORT int WINAPI EnumFontFamiliesA(HDC dc, LPCSTR family, FONTPROC proc, LPARAM data);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT UINT WINAPI GetACP(void);

#define MARK 1234u
#define ROOM 1200
#define FONT_BYTES 60
#define NAME_BYTES 96
#define METRIC_BYTES 56
#define MORE_BYTES 16
#define TRUETYPE_FONTTYPE 4u

typedef struct {
    BYTE font[FONT_BYTES + NAME_BYTES];
    BYTE metric[METRIC_BYTES + MORE_BYTES];
    DWORD type;
} SEEN;

static SEEN seen[ROOM];
static int families;
static int calls;
static int differ_font;
static int differ_names;
static int differ_metric;
static int differ_more;
static int differ_type;
static int first_differ;
static int stop_after;
static int answer_with;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static int same(const BYTE *a, const BYTE *b, int from, int bytes) {
    int i;
    for (i = from; i < from + bytes; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

/* 名前の欄は NUL まで比べる (後ろは決まっていない)。 */
static int same_text(const BYTE *a, const BYTE *b, int from, int room) {
    int i;
    for (i = from; i < from + room; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
        if (a[i] == 0) {
            return 1;
        }
    }
    return 1;
}

static int CALLBACK remember(const BYTE *font, const BYTE *metric, DWORD type, LPARAM data) {
    int i;
    (void)data;
    if (families < ROOM) {
        SEEN *to = &seen[families];
        for (i = 0; i < FONT_BYTES + NAME_BYTES; i++) {
            to->font[i] = font[i];
        }
        for (i = 0; i < METRIC_BYTES + MORE_BYTES; i++) {
            to->metric[i] = (i < METRIC_BYTES || (type & TRUETYPE_FONTTYPE)) ? metric[i] : 0;
        }
        to->type = type;
    }
    families++;
    return 1;
}

static int CALLBACK compare(const BYTE *font, const BYTE *metric, DWORD type, LPARAM data) {
    int before = differ_font + differ_names + differ_metric + differ_more + differ_type;
    if (data != 0x5A5A1234) {
        differ_type++;
    }
    if (calls < families && calls < ROOM) {
        const SEEN *was = &seen[calls];
        differ_font += !(same(font, was->font, 0, 28) && same_text(font, was->font, 28, 32));
        differ_names += !(same_text(font, was->font, 60, 64) && same_text(font, was->font, 124, 32));
        differ_metric += !same(metric, was->metric, 0, 53);
        differ_more += (type & TRUETYPE_FONTTYPE) && !same(metric, was->metric, 56, 16);
        differ_type += type != was->type;
    }
    if (before == 0 && differ_font + differ_names + differ_metric + differ_more + differ_type != 0) {
        int i;
        first_differ = calls;
        put(" differ font=");
        for (i = 0; i < 28; i += 4) {
            put_hex(*(const DWORD *)(font + i));
        }
        put(" face=");
        put((const char *)font + 28);
        put(" was=");
        put((const char *)seen[calls].font + 28);
        put("\r\n");
    }
    calls++;
    return calls == stop_after ? 0 : answer_with;
}

static void enumerate(const char *name, HDC dc, const char *family, int stop, int answer) {
    int got;
    families = 0;
    got = EnumFontFamiliesA(dc, family, remember, 0);
    put(name);
    put_value(" families", (DWORD)families);
    put_value(" returned", (DWORD)got);
    put("\r\n");
    calls = 0;
    differ_font = differ_names = differ_metric = differ_more = differ_type = 0;
    first_differ = -1;
    stop_after = stop;
    answer_with = answer;
    SetLastError(MARK);
    got = EnumFontsA(dc, family, compare, 0x5A5A1234);
    put_value(" fonts returned", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" calls", (DWORD)calls);
    put_value(" font", (DWORD)differ_font);
    put_value(" names", (DWORD)differ_names);
    put_value(" metric", (DWORD)differ_metric);
    put_value(" more", (DWORD)differ_more);
    put_value(" type", (DWORD)differ_type);
    put_value(" first", (DWORD)first_differ);
    put("\r\n");
}

void entry(void) {
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("enumfonts: start\r\n");
    line("acp", GetACP());
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    enumerate("all", screen, NULL, -1, 1);
    enumerate("memory", memory, NULL, -1, 1);
    enumerate("empty", screen, "", -1, 1);
    enumerate("arial", screen, "Arial", -1, 1);
    enumerate("upper", screen, "ARIAL", -1, 1);
    enumerate("missing", screen, "No Such Font", -1, 1);
    enumerate("stop.first", screen, NULL, 1, 1);
    enumerate("stop.third", screen, NULL, 3, 1);
    enumerate("answer.five", screen, "Arial", -1, 5);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("enumfonts: end\r\n");
    ExitProcess(42);
}
