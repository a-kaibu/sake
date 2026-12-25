/*
 * 欄より長い文字の入力欄の縦断シナリオ。体験版 c02c の入れ先の既定の名前は、フォルダのページの欄 (guest/wizedit.c) より長いので、全てを選んで
 * フォーカスを得た欄は文字を横へ送る。幅のぎりぎりの文字と長い文字で、送る量・挿入点・描き方と、挿入点の有り無しの組のフォーカスの移りを測る。
 * 終わりに、VCL がモーダルな処理の前後でする EnumThreadWindows と EnableWindow を測る。資源は guest/wizlong.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizlong"
#define WIZARD_PARTS_ONLY
#define WATCHED 20
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"

typedef struct {
    int cx;
    int cy;
} SIZE;

IMPORT BOOL WINAPI GetTextExtentPoint32A(HANDLE dc, const char *text, int length, SIZE *size);
IMPORT BOOL WINAPI HideCaret(HWND hwnd);
IMPORT BOOL WINAPI ShowCaret(HWND hwnd);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);
IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, WNDENUMPROC proc, LPARAM lparam);

#define ROWS 10
#define ROOM 160

/* 文字の幅の合計。最後の 0 は体験版と同じ形の日本語の名前。 */
static const int WIDTHS[ROWS] = {378, 379, 380, 381, 382, 390, 430, 600, 900, 0};
static const char LONG_PATH[] = "C:\\Program Files (x86)\\\x8c\xa9\x96{\x82\xcc\x92\xb7\x82\xa2\x96\xbc\x91O\x81`\x97\x93\x82\xc9\x93\xfc\x82\xe7\x82\xc8\x82\xa2\x82\xe0\x82\xcc\x81`\x91\xcc\x8c\xb1\x94\xc5";
static char texts[ROWS][ROOM];
static HWND fields[ROWS];
static const char *NAMES[ROWS] = {"w378", "w379", "w380", "w381", "w382", "w390", "w430", "w600", "w900", "long"};
static HWND disabled[8];
static int disabled_count;

static int width_of(HANDLE dc, const char *text, int length) {
    SIZE size = {0, 0};
    GetTextExtentPoint32A(dc, text, length, &size);
    return size.cx;
}

/* 幅がちょうど `target` になる文字を作る: 太さの違う文字を順に並べ、終わりを空白と狭い文字の組で合わせる。 */
static void fill(HANDLE dc, char *text, int target) {
    static const char PATTERN[] = "C:\\Program Files\\Wide Name";
    static const char TAILS[] = " iWnl.m";
    int length = 0;
    int i;
    int j;
    int k;
    while (width_of(dc, text, length) < target - 24) {
        text[length] = PATTERN[length % (sizeof(PATTERN) - 1)];
        length++;
    }
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 8; j++) {
            for (k = 0; k < 8; k++) {
                int end = length;
                if (i < 7) {
                    text[end++] = TAILS[i];
                }
                if (j < 7) {
                    text[end++] = TAILS[j];
                }
                if (k < 7) {
                    text[end++] = TAILS[k];
                }
                text[end] = 0;
                if (end != length && text[end - 1] != ' ' && width_of(dc, text, end) == target) {
                    return;
                }
            }
        }
    }
    text[length] = 0;
}

/* 文字ごとの左端。 */
static void places(const char *name, HWND hwnd) {
    static char text[ROOM];
    RECT rect = {0, 0, 0, 0};
    int saved = logging;
    int i;
    logging = 0;
    put(name);
    put(" text=");
    SendMessageA(hwnd, WM_GETTEXT, sizeof(text), (LPARAM)text);
    put(text);
    put_value(" sel", (DWORD)SendMessageA(hwnd, EM_GETSEL, 0, 0));
    SendMessageA(hwnd, EM_GETRECT, 0, (LPARAM)&rect);
    put_rect(" format", &rect);
    put(" at");
    for (i = 0; i < ROOM; i++) {
        DWORD at = (DWORD)SendMessageA(hwnd, EM_POSFROMCHAR, i, 0);
        if (at == 0xFFFFFFFFu) {
            put_value(" end", i);
            break;
        }
        put(" ");
        put_hex(at);
    }
    put("\r\n");
    logging = saved;
}

/* 欄の絵。挿入点は隠して書く。 */
static void field_picture(const char *name, HWND form, int row) {
    call_begin("hide");
    call_end("hide", (DWORD)HideCaret(fields[row]));
    quiet_wait();
    picture(name, form, 44, 64 + row * 20, 391, 20);
    call_begin("show");
    call_end("show", (DWORD)ShowCaret(fields[row]));
}

static BOOL CALLBACK each(HWND hwnd, LPARAM lparam) {
    put_window("each", hwnd);
    put_value(" main", hwnd == main_form);
    put_value(" lparam", (DWORD)lparam);
    put_value(" error", GetLastError());
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    put_value(" enabled", (DWORD)IsWindowEnabled(hwnd));
    put("\r\n");
    if (lparam != 0 && IsWindowVisible(hwnd) && IsWindowEnabled(hwnd)) {
        disabled[disabled_count++] = hwnd;
        call_begin("disable");
        call_end("disable", (DWORD)EnableWindow(hwnd, 0));
        state("disabled");
        SetLastError(0x777);
    }
    return lparam != 2;
}

static void enumerate(const char *name, DWORD thread, LPARAM lparam) {
    call_begin(name);
    call_end(name, (DWORD)EnumThreadWindows(thread, each, lparam));
}

/* 挿入点を持たない欄の HideCaret と ShowCaret。 */
static void other_caret(void) {
    call_begin("hide.other");
    call_end("hide.other", (DWORD)HideCaret(fields[0]));
    call_begin("show.other");
    call_end("show.other", (DWORD)ShowCaret(fields[0]));
}

static void lose_and_gain(HWND form) {
    focus("long.first", fields[9], next);
    caret("long.first");
    places("long.first", fields[9]);
    deliver();
    field_picture("long.focused", form, 9);
    focus("long.next", next, fields[9]);
    places("long.next", fields[9]);
    deliver();
    quiet_wait();
    picture("long.left", form, 44, 64 + 9 * 20, 391, 20);
    focus("long.again", fields[9], next);
    caret("long.again");
    places("long.again", fields[9]);
    deliver();
    focus("w600.direct", fields[7], fields[9]);
    caret("w600.direct");
    deliver();
    other_caret();
}

void entry(void) {
    HWND form;
    HWND inner;
    HWND page;
    HWND browse;
    HWND empty;
    HANDLE dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    form = open_wizard(&inner);
    for (i = 6; i < 7 + ROWS; i++) {
        inherited[i] = inherited[5];
    }
    inherited[17] = inherited[4];
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 46, 66, 487, 219, inner);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, small);
    for (i = 0; i < ROWS; i++) {
        if (WIDTHS[i] != 0) {
            fill(dc, texts[i], WIDTHS[i]);
        } else {
            int at;
            for (at = 0; at < (int)sizeof(LONG_PATH); at++) {
                texts[i][at] = LONG_PATH[at];
            }
        }
        fields[i] = window(NAMES[i], 7 + i, "SakeField", 0x200, WS_FIELD, texts[i], 0, i * 20, 387, 20, page);
        SendMessageA(fields[i], WM_SETFONT, (WPARAM)small, 1);
        SendMessageA(fields[i], EM_SETMARGINS, 3, 0);
        places(NAMES[i], fields[i]);
        reveal(fields[i]);
    }
    browse = window("browse", 17, "SakeButton", 0, 0x44010000u, "\x8eQ\x8f\xc6(&R)...", 398, 77, 88, 21, page);
    SendMessageA(browse, WM_SETFONT, (WPARAM)small, 1);
    reveal(browse);
    logging = 1;
    empty = window("empty", 6, "SakeField", 0x200, WS_FIELD, "", 398, 120, 80, 20, page);
    reveal(page);
    deliver();
    logging = 0;
    quiet_wait();
    picture("browse", form, 442, 141, 92, 25);
    picture("w382.before", form, 44, 64 + 4 * 20, 391, 20);
    picture("w900.before", form, 44, 64 + 8 * 20, 391, 20);
    picture("long.before", form, 44, 64 + 9 * 20, 391, 20);
    logging = 1;
    lose_and_gain(form);
    logging = 0;
    for (i = 0; i < 9; i++) {
        focus(NAMES[i], fields[i], i == 0 ? fields[7] : fields[i - 1]);
        caret(NAMES[i]);
        places(NAMES[i], fields[i]);
        if (i == 0) {
            quiet_wait();
            places("w600.left", fields[7]);
            picture("w600.left", form, 44, 64 + 7 * 20, 391, 20);
        }
        if (i == 3 || i == 4 || i == 6) {
            field_picture(NAMES[i], form, i);
        }
    }
    quiet_wait();
    logging = 1;
    enumerate("enum.list", GetCurrentThreadId(), 0);
    enumerate("enum.other", GetCurrentThreadId() + 1, 0);
    enumerate("enum.stop", GetCurrentThreadId(), 2);
    for (i = disabled_count; i > 0; i--) {
        call_begin("enable");
        call_end("enable", (DWORD)EnableWindow(disabled[i - 1], 1));
        state("enabled");
    }
    disabled_count = 0;
    enumerate("enum.disable", GetCurrentThreadId(), 1);
    for (i = disabled_count; i > 0; i--) {
        call_begin("enable");
        call_end("enable", (DWORD)EnableWindow(disabled[i - 1], 1));
        state("enabled");
    }
    deliver();
    call_begin("top");
    call_end("top", (DWORD)SetWindowPos(form, NULL, 0, 0, 0, 0, 3));
    deliver();
    enumerate("enum.raised", GetCurrentThreadId(), 0);
    put(SCENARIO ": end\r\n");
    ExitProcess(empty == NULL ? 1 : 42);
}
