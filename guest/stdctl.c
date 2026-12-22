/*
 * LISTBOX・BUTTON・STATIC を元にしたゲストのクラスの隠れた子の縦断シナリオ (user32 の GetClassInfoA・CreateWindowExA・CallWindowProcA・
 * SendMessageA・SetWindowPos・DestroyWindow)。体験版 c02c の Inno Setup の子 trial.tmp は、部品の一覧 (TNewCheckListBox)、
 * 「キャンセル」と「次へ」(TNewButton)、説明の文字 (TNewStaticText) を、GetClassInfoA で得たシステムのクラスの手続きだけを自分の
 * ものに替えたクラスで作り、元の手続きは CallWindowProcA で呼ぶ。体験版と同じ Common-Controls 6 の manifest (guest/stdctl.rc) を持つ。
 *
 * 元の手続きに渡すメッセージと答え、親に届くメッセージを入れ子の深さをつけて書く。番地とハンドルの引数は書かない。
 */
#include "winlog.h"
#include "derived.h"

IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

#define LB_RESETCONTENT 0x0184u
#define LB_GETCOUNT 0x018Bu
#define LB_GETTOPINDEX 0x018Eu
#define LB_SETTOPINDEX 0x0197u
#define LB_GETITEMHEIGHT 0x01A1u
#define BM_GETSTATE 0x00F2u
#define BM_GETCHECK 0x00F0u
#define WM_GETFONT 0x0031u
#define WM_GETDLGCODE 0x0087u

static void tell(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(hwnd, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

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

static void ask(const char *name, HWND hwnd) {
    static char text[64];
    LRESULT font;
    put_family(name, hwnd);
    logging = 0;
    font = SendMessageA(hwnd, WM_GETFONT, 0, 0);
    logging = 1;
    put_value("font.given", font == (LRESULT)GetStockObject(17));
    put_value(" none", font == 0);
    put("\r\n");
    tell("code", hwnd, WM_GETDLGCODE, 0, 0);
    tell("length", hwnd, WM_GETTEXTLENGTH, 0, 0);
    tell("text", hwnd, WM_GETTEXT, 64, (LPARAM)text);
    put("text ");
    put(text);
    put("\r\n");
}

static void button(HWND push, HWND page) {
    ask("made", push);
    tell("state", push, BM_GETSTATE, 0, 0);
    tell("check", push, BM_GETCHECK, 0, 0);
    tell("reflected", push, CN_PARENTNOTIFY, 1, 0);
    tell("setfont", push, WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    tell("settext", push, WM_SETTEXT, 0, (LPARAM)"&Other");
    place("below", push, page, 0, 0, 0, 0, 0x13u);
    place("show", push, NULL, 0, 0, 0, 0, 0x57u);
    ask("placed", push);
}

void entry(void) {
    WNDCLASSA wc;
    WNDCLASSA info;
    HWND form;
    HWND page;
    HWND list;
    HWND push;
    HWND chosen;
    HWND label;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("stdctl: start\r\n");
    module = GetModuleHandleA(NULL);
    class_info("own.edit", module, "EDIT", &info);
    class_info("own.listbox", module, "LISTBOX", &info);
    class_info("own.button", module, "BUTTON", &info);
    class_info("own.button.again", module, "BUTTON", &info);
    class_info("own.missing", module, "SakeNone", &info);
    class_info("button", NULL, "BUTTON", &info);
    class_info("static", NULL, "STATIC", &info);
    class_info("own.static", module, "STATIC", &info);
    class_info("combobox", NULL, "COMBOBOX", &info);
    class_info("combobox.again", NULL, "COMBOBOX", &info);
    class_info("own.scrollbar", module, "SCROLLBAR", &info);
    class_info("scrollbar", NULL, "SCROLLBAR", &info);
    class_info("edit", NULL, "EDIT", &info);
    derive("listbox", "LISTBOX", "SakeList", 2, 2);
    derive("button", "BUTTON", "SakeButton", 3, 4);
    derive("static", "STATIC", "SakeLabel", 5, 5);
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
    page = window("page", 1, "SakePage", 0, WS_PAGE, NULL, 0, 0, 487, 219, form);
    list = window("list", 2, "SakeList", 0x200, 0x44310161u, NULL, 0, 56, 487, 133, page);
    ask("made", list);
    tell("count", list, LB_GETCOUNT, 0, 0);
    tell("top", list, LB_GETTOPINDEX, 0, 0);
    tell("reflected", list, CN_PARENTNOTIFY, 1, 0);
    tell("settop", list, LB_SETTOPINDEX, 0, 0);
    tell("height", list, LB_GETITEMHEIGHT, 0, 0);
    tell("setfont", list, WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    tell("height", list, LB_GETITEMHEIGHT, 0, 0);
    place("move", list, NULL, 0, 56, 487, 133, 0x14u);
    place("keep", list, NULL, 0, 0, 0, 0, 0x13u);
    tell("reset", list, LB_RESETCONTENT, 0, 0);
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(list, NULL, 1));
    tell("count", list, LB_GETCOUNT, 0, 0);
    ask("placed", list);
    push = window("push", 3, "SakeButton", 0, 0x44010000u, "Cancel", 471, 302, 97, 21, form);
    button(push, page);
    chosen = window("chosen", 4, "SakeButton", 0, 0x44010001u, "&Next >", 362, 302, 97, 21, form);
    button(chosen, page);
    label = window("label", 5, "SakeLabel", 0, 0x44000180u, "Welcome to the wizard", 205, 64, 351, 222, page);
    ask("made", label);
    tell("reflected", label, CN_PARENTNOTIFY, 1, 0);
    tell("setfont", label, WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    tell("settext", label, WM_SETTEXT, 0, (LPARAM)"Other text");
    place("keep", label, NULL, 0, 0, 0, 0, 0x13u);
    ask("placed", label);
    drain();
    call_begin("destroy.push");
    call_end("destroy.push", (DWORD)DestroyWindow(push));
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("stdctl: end\r\n");
    ExitProcess(42);
}
