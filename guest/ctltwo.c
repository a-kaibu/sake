/*
 * LISTBOX・STATIC・RichEdit20A・BUTTON を元にしたゲストのクラスの子が、同じプロセスに二つ目以降で作られるときと、ボタンが孫のときの
 * 縦断シナリオ (guest/stdctl.c の続き)。体験版 c02c の Inno Setup の子 trial.tmp は、どのページにも TNewStaticText を並べ、使用許諾の
 * ページの文書 (RichEdit20A) を作った後でボタンを作る。体験版と同じ Common-Controls 6 の manifest (guest/ctltwo.rc) を持つ。
 */
#include "winlog.h"
#include "derived.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define WM_QUERYUISTATE 0x0129u

static void place(const char *name, HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags) {
    BOOL done;
    call_begin(name);
    done = SetWindowPos(hwnd, after, x, y, cx, cy, flags);
    call_end(name, (DWORD)done);
}

static void derive(const char *name, const char *base, const char *derived, int first, int last) {
    WNDCLASSA info;
    WNDCLASSA wc;
    int i;
    class_info(name, NULL, base, &info);
    wc = info;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = derived;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    for (i = first; i <= last; i++) {
        inherited[i] = info.proc;
    }
}

static void move(HWND hwnd, int x, int y, int cx, int cy) {
    call_begin("movewindow");
    call_end("movewindow", (DWORD)MoveWindow(hwnd, x, y, cx, cy, 1));
}

static void text_length(const char *name, HWND hwnd) {
    int saved = logging;
    logging = 0;
    put_value(name, (DWORD)SendMessageA(hwnd, WM_GETTEXTLENGTH, 0, 0));
    logging = saved;
    put("\r\n");
}

void entry(void) {
    static char title[400];
    WNDCLASSA wc;
    HWND form;
    HWND page;
    HWND other;
    HWND made[4];
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctltwo: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("load.riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put("\r\n");
    derive("richedit20a", "RichEdit20A", "SakeViewer", 2, 2);
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakePage";
    put_value("class.page", RegisterClassA(&wc) != 0);
    put("\r\n");
    form = CreateWindowExA(0, "SakePage", "SakePage", WS_FORM, 214, 174, 596, 371, NULL, NULL, module, NULL);
    watch(0, form, "form");
    drain();
    logging = 1;
    page = window("page", 1, "SakePage", 0, WS_PAGE, "", 0, 0, 487, 219, form);
    made[0] = window("viewer", 2, "SakeViewer", 0x200, 0x44210844u, "", 0, 22, 487, 189, page);
    derive("listbox", "LISTBOX", "SakeList", 3, 4);
    made[1] = window("list", 3, "SakeList", 0x200, 0x44310161u, NULL, 0, 56, 487, 133, page);
    move(made[1], 0, 56, 487, 133);
    move(made[1], 4, 60, 487, 133);
    move(made[1], 4, 60, 400, 100);
    made[2] = window("list2", 4, "SakeList", 0x200, 0x44310161u, NULL, 0, 56, 487, 133, page);
    derive("button", "BUTTON", "SakeButton", 5, 5);
    window("grandchild", 5, "SakeButton", 0, 0x44010000u, "On page", 4, 5, 97, 21, page);
    window("child", 5, "SakeButton", 0, 0x44010000u, "On form", 471, 302, 97, 21, form);
    /* 5 番の手続きはボタンのもの。other は SakePage なので外す。 */
    inherited[5] = NULL;
    other = window("other", 5, "SakePage", 0, WS_PAGE, "", 0, 0, 487, 219, form);
    put_value("other.uistate", (DWORD)SendMessageA(other, WM_QUERYUISTATE, 0, 0));
    put("\r\n");
    call_begin("destroy.lists");
    DestroyWindow(made[1]);
    call_end("destroy.lists", (DWORD)DestroyWindow(made[2]));
    derive("static", "STATIC", "SakeLabel", 3, 5);
    for (i = 0; i < 399; i++) {
        title[i] = (char)('a' + i % 26);
    }
    made[1] = window("label", 3, "SakeLabel", 0, 0x44000180u, title, 205, 64, 351, 222, page);
    text_length("label.length", made[1]);
    made[2] = window("label2", 4, "SakeLabel", 0, 0x44000180u, "Second", 205, 64, 351, 222, page);
    move(made[2], 205, 64, 351, 222);
    move(made[2], 205, 64, 300, 40);
    place("sized", made[2], NULL, 0, 0, 310, 50, 0x16u);
    move(made[2], 200, 60, 320, 60);
    made[3] = window("label3", 5, "SakeLabel", 0, 0x44000180u, "", 0, 0, 0, 0, other);
    text_length("label3.length", made[3]);
    drain();
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("ctltwo: end\r\n");
    ExitProcess(42);
}
