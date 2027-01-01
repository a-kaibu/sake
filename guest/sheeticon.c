/*
 * comctl32 の PropertySheetA の、シートとページのアイコンの指定 (PSH_USEHICON・PSH_USEICONID・PSP_USEHICON・PSP_USEICONID) を
 * 問うゲスト。シートの題名の欄のアイコン、タブの像の並びと見出しの像の番号、見出しの長方形、ページの位置を書く。
 */
#define OUT_HELD 0x10000
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

IMPORT int WINAPI PropertySheetA(const void *header);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
typedef struct { BOOL icon; DWORD x, y; void *mask, *color; } ICONINFO;
IMPORT BOOL WINAPI GetIconInfo(HICON icon, ICONINFO *info);
IMPORT BOOL WINAPI ImageList_GetIconSize(void *list, int *width, int *height);
IMPORT int WINAPI ImageList_GetImageCount(void *list);

typedef unsigned short WORD;
typedef struct { DWORD size, flags; HINSTANCE instance; const void *template_; const void *icon; LPCSTR title; void *proc; DWORD param; void *callback; DWORD *refs; } PAGE;
typedef struct { DWORD size, flags; HWND parent; HINSTANCE instance; const void *icon; LPCSTR caption; UINT count; DWORD start; void *pages; void *callback; } HEADER;
typedef struct { HWND from; UINT id; int code; LPARAM param; } NOTIFY;
typedef struct { UINT mask; DWORD state, state_mask; char *text; int size; int image; LPARAM param; } ITEM;

#define PSH_USEHICON 0x2u
#define PSH_USEICONID 0x4u
#define PSH_PROPSHEETPAGE 0x8u
#define PSP_DLGINDIRECT 0x1u
#define PSP_USEHICON 0x2u
#define PSP_USEICONID 0x4u

_Alignas(4) static WORD body[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

static HICON own;

static void number(LONG value) {
    char text[12];
    int at = 11;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest != 0);
    if (value < 0) {
        text[--at] = '-';
    }
    put(text + at);
}

static void pair(const char *name, LONG first, LONG second) {
    put(name);
    number(first);
    put(",");
    number(second);
}

static void icon(const char *name, LRESULT found) {
    put(name);
    put(found == 0 ? "none" : (HICON)found == own ? "own" : "other");
}

static void report(HWND sheet, HWND page) {
    HWND tabs = GetDlgItem(sheet, 12320);
    void *list = (void *)SendMessageA(tabs, 0x1302, 0, 0);
    int count = (int)SendMessageA(tabs, 0x1304, 0, 0);
    int i, width = 0, height = 0;
    RECT base, area;
    icon("  small ", SendMessageA(sheet, 0x7f, 0, 0));
    icon(" big ", SendMessageA(sheet, 0x7f, 1, 0));
    put("\r\n  sheet ");
    put_hex((DWORD)GetWindowLongA(sheet, -16));
    put(" ");
    put_hex((DWORD)GetWindowLongA(sheet, -20));
    GetWindowRect(sheet, &base);
    pair(" ", base.right - base.left, base.bottom - base.top);
    put("\r\n  tabs ");
    put_hex((DWORD)GetWindowLongA(tabs, -16));
    GetWindowRect(tabs, &area);
    pair(" at ", area.left - base.left, area.top - base.top);
    pair(" ", area.right - area.left, area.bottom - area.top);
    GetWindowRect(page, &area);
    pair(" page at ", area.left - base.left, area.top - base.top);
    pair(" ", area.right - area.left, area.bottom - area.top);
    put("\r\n  list ");
    if (list == 0) {
        put("none");
    } else {
        ImageList_GetIconSize(list, &width, &height);
        number(ImageList_GetImageCount(list));
        pair(" of ", width, height);
    }
    put("\r\n");
    for (i = 0; i < count; i++) {
        ITEM item = {2, 0, 0, 0, 0, -7, 0};
        SendMessageA(tabs, 0x1305, (WPARAM)i, (LPARAM)&item);
        SendMessageA(tabs, 0x130a, (WPARAM)i, (LPARAM)&area);
        put("  item image ");
        number(item.image);
        pair(" rect ", area.left, area.top);
        pair(" ", area.right, area.bottom);
        put("\r\n");
    }
}

static LRESULT CALLBACK proc(HWND page, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    if (message == 0x4e && ((NOTIFY *)lparam)->code == -200) {
        PostMessageA(page, WM_APP, 0, 0);
    }
    if (message == WM_APP) {
        report(GetParent(page), page);
        PostMessageA(GetParent(page), 0x400 + 113, 5, 0);
    }
    return 0;
}

static void make(void) {
    static BYTE and_bits[128], xor_bits[128];
    int i;
    for (i = 0; i < 128; i++) {
        xor_bits[i] = 0xff;
    }
    own = CreateIcon(GetModuleHandleA(0), 32, 32, 1, 1, and_bits, xor_bits);
}

/* アイコンの指定の無いものは 0、作ったアイコンは OWN、資源の番号はその値 */
#define OWN ((const void *)1)

static const void *marked(const void *mark) {
    return mark == OWN ? (const void *)own : mark;
}

/* `flags` はヘッダー、`first` と `second` はページの旗に足すアイコンの指定。`mark` はヘッダーとページのアイコン */
static void run(const char *name, DWORD flags, const void *mark, DWORD first, const void *first_mark, DWORD second, const void *second_mark) {
    PAGE pages[2];
    HEADER header = {sizeof(HEADER), 0, 0, 0, 0, "Sheet", 2, 0, 0, 0};
    ICONINFO info;
    int i;
    make();
    for (i = 0; i < 2; i++) {
        PAGE page = {sizeof(PAGE), PSP_DLGINDIRECT, 0, body, 0, 0, 0, 0, 0, 0};
        page.instance = GetModuleHandleA(0);
        page.proc = (void *)proc;
        pages[i] = page;
    }
    pages[0].flags |= first;
    pages[0].icon = marked(first_mark);
    pages[1].flags |= second;
    pages[1].icon = marked(second_mark);
    header.instance = GetModuleHandleA(0);
    header.flags = PSH_PROPSHEETPAGE | flags;
    header.icon = marked(mark);
    header.pages = pages;
    put(name);
    put("\r\n");
    SetLastError(1234);
    i = PropertySheetA(&header);
    put(" returned ");
    number(i);
    put(GetIconInfo(own, &info) ? " kept" : " destroyed");
    put("\r\n");
}

void entry(void) {
    const void *stock = (const void *)32512;
    const void *resource = (const void *)100;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sheeticon: start\r\n");
    run("plain", 0, 0, 0, 0, 0, 0);
    run("sheet handle", PSH_USEHICON, OWN, 0, 0, 0, 0);
    run("sheet name", PSH_USEICONID, resource, 0, 0, 0, 0);
    run("sheet stock name", PSH_USEICONID, stock, 0, 0, 0, 0);
    run("first page", 0, 0, PSP_USEHICON, OWN, 0, 0);
    run("second page", 0, 0, 0, 0, PSP_USEHICON, OWN);
    run("both pages", 0, 0, PSP_USEHICON, OWN, PSP_USEHICON, OWN);
    run("page name", 0, 0, PSP_USEICONID, resource, 0, 0);
    run("page missing name", 0, 0, PSP_USEICONID, stock, 0, 0);
    put("sheeticon: end\r\n");
    put_held();
    ExitProcess(42);
}
