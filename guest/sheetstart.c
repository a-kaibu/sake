/*
 * comctl32 (5.82) の、PSH_USEPSTARTPAGE (始めのページを題名で指定する) を問うゲスト。ページの題名はひな形の題名と
 * PSP_USETITLE で与え、開いたシートのタブの今の番号、題名の欄の文字、初期化を受けたページ、返り値を書く。
 */
#define OUT_HELD 0x10000
#include "out.h"
#include "user.h"

typedef unsigned short WORD;

IMPORT int WINAPI PropertySheetA(const void *header);
IMPORT int WINAPI PropertySheetW(const void *header);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int count);

typedef struct { DWORD size, flags; HINSTANCE instance; const void *template_; const void *icon; const void *title; void *proc; DWORD param; void *callback; DWORD *refs; } PAGE;
typedef struct { DWORD size, flags; HWND parent; HINSTANCE instance; const void *icon; const void *caption; UINT count; const void *start; void *pages; void *callback; } HEADER;
typedef struct { HWND from; UINT id; int code; LPARAM param; } NOTIFY;

#define PSH_PROPSHEETPAGE 0x8u
#define PSH_USEPSTARTPAGE 0x40u
#define PSP_DLGINDIRECT 0x1u
#define PSP_USETITLE 0x8u

_Alignas(4) static WORD body[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

static void number(DWORD value) {
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND page, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    if (message == 0x110) {
        put("  init ");
        number(((PAGE *)lparam)->param);
        put("\r\n");
    }
    if (message == 0x4e && ((NOTIFY *)lparam)->code == -200) {
        put("  active ");
        number((DWORD)((NOTIFY *)lparam)->from == (DWORD)GetParent(page));
        put("\r\n");
        PostMessageA(page, WM_APP, 0, 0);
    }
    if (message == WM_APP) {
        HWND sheet = GetParent(page);
        char text[32];
        GetWindowTextA(sheet, text, 32);
        put("  current ");
        number((DWORD)SendMessageA(GetDlgItem(sheet, 12320), 0x130b, 0, 0));
        put(" ");
        put(text);
        put("\r\n");
        PostMessageA(sheet, 0x400 + 113, 5, 0);
    }
    return 0;
}

/* `titles[i]` が非 NULL なら PSP_USETITLE の題名。NULL ならひな形の題名 "Tit"。 */
static void run(const char *name, const void *start, int wide, const void *const *titles) {
    PAGE pages[3];
    HEADER header = {sizeof(HEADER), PSH_PROPSHEETPAGE | PSH_USEPSTARTPAGE, 0, 0, 0, 0, 3, 0, 0, 0};
    int i, result;
    for (i = 0; i < 3; i++) {
        PAGE page = {sizeof(PAGE), PSP_DLGINDIRECT, 0, body, 0, 0, 0, 0, 0, 0};
        page.instance = GetModuleHandleA(0);
        page.proc = (void *)proc;
        page.param = (DWORD)i;
        if (titles[i] != 0) {
            page.flags |= PSP_USETITLE;
            page.title = titles[i];
        }
        pages[i] = page;
    }
    header.instance = GetModuleHandleA(0);
    header.caption = wide ? (const void *)L"Sheet" : (const void *)"Sheet";
    header.start = start;
    header.pages = pages;
    put(name);
    put("\r\n");
    SetLastError(1234);
    result = wide ? PropertySheetW(&header) : PropertySheetA(&header);
    put(" returned ");
    number((DWORD)result);
    put("\r\n");
}

void entry(void) {
    static const void *const names[] = {"Alpha", "Beta", "Gamma"};
    static const void *const mixed[] = {0, "Beta", "Beta"};
    static const void *const last_template[] = {"Alpha", "Beta", 0};
    static const void *const pair_first[] = {"Beta", "Beta", "Gamma"};
    static const void *const wide_template[] = {L"Alpha", L"Beta", 0};
    static const void *const wide_names[] = {L"Alpha", L"Beta", L"Gamma"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sheetstart: start\r\n");
    run("third", "Gamma", 0, names);
    run("second", "Beta", 0, names);
    run("first", "Alpha", 0, names);
    run("other case", "gAMMA", 0, names);
    run("missing", "Delta", 0, names);
    run("prefix", "Gam", 0, names);
    run("empty", "", 0, names);
    run("null", 0, 0, names);
    run("template title", "Tit", 0, mixed);
    run("twice", "Beta", 0, mixed);
    run("wide third", L"Gamma", 1, wide_names);
    run("wide missing", L"Delta", 1, wide_names);
    run("template title last", "Tit", 0, last_template);
    run("first two", "Beta", 0, pair_first);
    run("wide template title", L"Tit", 1, wide_template);
    put("sheetstart: end\r\n");
    put_held();
    ExitProcess(42);
}
