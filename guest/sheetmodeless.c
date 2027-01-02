/*
 * comctl32 (5.82) の、PSH_MODELESS のシートを問うゲスト。PropertySheetA の答えとシートの見え方、持ち主の有効さ、
 * PSM_ISDIALOGMESSAGE の輪、PSM_PRESSBUTTON・WM_CLOSE・WM_COMMAND の後の PSM_GETCURRENTPAGEHWND、ページの知らせと消える順を書く。
 */
#define OUT_HELD 0x10000
#include "out.h"
#include "user.h"

typedef unsigned short WORD;

IMPORT int WINAPI PropertySheetA(const void *header);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);

typedef struct { DWORD size, flags; HINSTANCE instance; const void *template_; const void *icon; const void *title; void *proc; DWORD param; void *callback; DWORD *refs; } PAGE;
typedef struct { DWORD size, flags; HWND parent; HINSTANCE instance; const void *icon; const void *caption; UINT count; DWORD start; void *pages; void *callback; } HEADER;
typedef struct { HWND from; UINT id; int code; LPARAM param; } NOTIFY;

#define PSH_PROPSHEETPAGE 0x8u
#define PSH_MODELESS 0x400u
#define PSP_DLGINDIRECT 0x1u
#define PSP_USECALLBACK 0x80u
#define PSM_PRESSBUTTON 0x471u
#define PSM_ISDIALOGMESSAGE 0x475u
#define PSM_GETCURRENTPAGEHWND 0x476u

_Alignas(4) static WORD body[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

static void number(DWORD value) {
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND page, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)page;
    (void)wparam;
    if (message == 0x110 || message == 2 || message == 0x82) {
        put("  page ");
        number(message);
        put("\r\n");
    }
    if (message == 0x4e) {
        put("  notify ");
        number((DWORD)((NOTIFY *)lparam)->code);
        put("\r\n");
    }
    return 0;
}

static UINT CALLBACK lived(HWND page, UINT message, PAGE *info) {
    (void)page;
    (void)info;
    put("  callback ");
    number(message);
    put("\r\n");
    return 1;
}

static void asked(const char *label, HWND sheet, HWND target) {
    MSG msg = {0};
    msg.hwnd = target;
    put(label);
    number((DWORD)SendMessageA(sheet, PSM_ISDIALOGMESSAGE, 0, (LPARAM)&msg));
    put("\r\n");
}

/* 壊れたシートへは尋ねず、見えず活性でなく焦点も無いと書く。 */
static void state(const char *label, HWND sheet, HWND owner) {
    HWND focus = GetFocus();
    if (!IsWindow(sheet)) {
        put(label);
        put(" window=0x00000000 visible=0x00000000 current=0x00000000 active=");
        number((DWORD)(GetActiveWindow() == sheet));
        put(" focus=");
        number(focus == 0 ? 0u : (DWORD)GetDlgCtrlID(focus));
        if (owner != 0) {
            put(" owner=");
            number((DWORD)IsWindowEnabled(owner));
        }
        put("\r\n");
        return;
    }
    put(label);
    put(" window=");
    number((DWORD)IsWindow(sheet));
    put(" visible=");
    number((DWORD)IsWindowVisible(sheet));
    put(" current=");
    number((DWORD)(SendMessageA(sheet, PSM_GETCURRENTPAGEHWND, 0, 0) != 0));
    put(" active=");
    number((DWORD)(GetActiveWindow() == sheet));
    put(" focus=");
    number(focus == 0 ? 0u : (DWORD)GetDlgCtrlID(focus));
    if (owner != 0) {
        put(" owner=");
        number((DWORD)IsWindowEnabled(owner));
    }
    put("\r\n");
}

static void pump(HWND sheet) {
    MSG msg;
    int i;
    for (i = 0; i < 200 && PeekMessageA(&msg, 0, 0, 0, 1); i++) {
        if (!SendMessageA(sheet, PSM_ISDIALOGMESSAGE, 0, (LPARAM)&msg)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
}

static void run(const char *name, HWND owner, UINT message, WPARAM wparam) {
    PAGE pages[2];
    HEADER header = {sizeof(HEADER), PSH_PROPSHEETPAGE | PSH_MODELESS, 0, 0, 0, "Sheet", 2, 0, 0, 0};
    int i;
    HWND sheet;
    for (i = 0; i < 2; i++) {
        PAGE page = {sizeof(PAGE), PSP_DLGINDIRECT | PSP_USECALLBACK, 0, body, 0, 0, 0, 0, 0, 0};
        page.callback = (void *)lived;
        page.instance = GetModuleHandleA(0);
        page.proc = (void *)proc;
        pages[i] = page;
    }
    header.instance = GetModuleHandleA(0);
    header.parent = owner;
    header.pages = pages;
    put(name);
    put("\r\n");
    SetLastError(1234);
    sheet = (HWND)PropertySheetA(&header);
    put(" returned ");
    number((DWORD)(sheet != 0 && (int)(DWORD)sheet != -1));
    put(" error=");
    number(GetLastError());
    put("\r\n");
    state(" created", sheet, owner);
    asked(" outside=", sheet, 0);
    asked(" inside=", sheet, sheet);
    pump(sheet);
    state(" pumped", sheet, owner);
    PostMessageA(sheet, message, wparam, 0);
    pump(sheet);
    state(" pressed", sheet, owner);
    put(" destroy=");
    number((DWORD)DestroyWindow(sheet));
    put("\r\n");
    state(" destroyed", sheet, owner);
}

void entry(void) {
    HWND owner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sheetmodeless: start\r\n");
    run("ok", 0, PSM_PRESSBUTTON, 3);
    run("cancel", 0, PSM_PRESSBUTTON, 5);
    run("apply", 0, PSM_PRESSBUTTON, 4);
    run("close", 0, 0x10, 0);
    run("command ok", 0, 0x111, 1);
    run("command cancel", 0, 0x111, 2);
    {
        WNDCLASSA wc = {0};
        wc.proc = (WNDPROC)DefWindowProcA;
        wc.instance = GetModuleHandleA(0);
        wc.class_name = "SakeSheetOwner";
        RegisterClassA(&wc);
        owner = CreateWindowExA(0, "SakeSheetOwner", "owner", 0x00CF0000u, 100, 100, 300, 220, 0, 0, wc.instance, 0);
    }
    /* 持ち主は見せない。見える持ち主があるときの破棄の活性の移り先はここでは問わない。 */
    run("owned ok", owner, PSM_PRESSBUTTON, 3);
    run("owned cancel", owner, PSM_PRESSBUTTON, 5);
    DestroyWindow(owner);
    put("sheetmodeless: end\r\n");
    put_held();
    ExitProcess(42);
}
