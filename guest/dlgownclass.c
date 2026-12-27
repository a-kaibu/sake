/*
 * ゲストの登録したクラスの部品を持つダイアログを問うゲスト。
 *
 * DS_SETFONT の DLGTEMPLATE に、ゲストのクラス "SakeBar" の見える部品と見えない部品、その後にボタンを置いて、
 * DialogBoxIndirectParamA で開く。部品のクラスの手続きが受け取るメッセージ (作成の引数のクラスの名前・題名・付加データと
 * WM_SETFONT を含む)、WM_INITDIALOG の時の子の並びと様式・位置・題名・書体を書き、EndDialog する。
 */
#include "winlog.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *out, int size);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *out, int size);

#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define WM_INITDIALOG 0x0110u

/* DLGTEMPLATE (旧い形)。WORD の列で作る。 */
/* 項目の 4 バイトの境界は番地で数えるので、テンプレートも 4 バイトの境界に置く。 */
static __attribute__((aligned(4))) WORD template_[256];
static int used;
static HWND dialog;

static void word(WORD value) {
    template_[used++] = value;
}

static void dword(DWORD value) {
    word((WORD)value);
    word((WORD)(value >> 16));
}

static void text(const char *s) {
    for (; *s; s++) {
        word((unsigned char)*s);
    }
    word(0);
}

static void item(DWORD style, short x, int id) {
    if (used & 1) {
        word(0);
    }
    dword(style);
    dword(0);
    word((WORD)x);
    word(10);
    word(50);
    word(14);
    word((WORD)id);
}

static void build(void) {
    dword(0x90c820c4u);
    dword(0);
    word(3);
    word(20);
    word(20);
    word(220);
    word(60);
    word(0);
    word(0);
    text("Bars");
    word(8);
    text("MS Shell Dlg");
    item(0x50000000u, 4, 5);
    text("SakeBar");
    text("first");
    word(0);
    item(0x40010000u, 60, 6);
    text("SakeBar");
    text("");
    word(0);
    item(0x50010000u, 120, 1);
    word(0xffff);
    word(0x0080);
    text("OK");
    word(0);
}

static const char *name_of(HWND hwnd) {
    int i;
    for (i = 0; i < WATCHED; i++) {
        if (watched[i] == hwnd) {
            return watched_names[i];
        }
    }
    return "other";
}

/* 部品の手続き。作成の引数の文字列と WM_SETFONT の中身を書く。 */
static LRESULT CALLBACK bar_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == 0x0081u) {
        watch(((const CREATESTRUCTA *)lparam)->menu == (HMENU)5 ? 1 : 2, hwnd, ((const CREATESTRUCTA *)lparam)->menu == (HMENU)5 ? "bar" : "hidden");
    }
    if (msg == WM_SETFONT) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" font", wparam != 0 && wparam == (WPARAM)SendMessageA(dialog, WM_GETFONT, 0, 0));
        put_value(" redraw", (DWORD)lparam);
        put("\r\n");
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    if (msg == 0x0081u || msg == 0x0001u) {
        const CREATESTRUCTA *create = (const CREATESTRUCTA *)lparam;
        indent();
        put(name_of(hwnd));
        put(" class=");
        put(create->class_name);
        put(" name=");
        put(create->name == NULL ? "(null)" : create->name);
        put_value(" instance", create->instance == GetModuleHandleA(NULL));
        put("\r\n");
    }
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static void describe(const char *label, HWND hwnd) {
    char buffer[32];
    RECT r;
    put(label);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, -16));
    put_value(" ex", (DWORD)GetWindowLongA(hwnd, -20));
    put_value(" id", (DWORD)GetWindowLongA(hwnd, GWL_ID));
    GetWindowRect(hwnd, &r);
    put_value(" width", (DWORD)(r.right - r.left));
    put_value(" height", (DWORD)(r.bottom - r.top));
    buffer[0] = 0;
    GetClassNameA(hwnd, buffer, sizeof buffer);
    put(" class=");
    put(buffer);
    buffer[0] = 0;
    GetWindowTextA(hwnd, buffer, sizeof buffer);
    put(" text=");
    put(buffer);
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_SETFONT) {
        dialog = hwnd;
        watch(0, hwnd, "dialog");
        put("dialog setfont\r\n");
        logging = 1;
    }
    if (msg == WM_INITDIALOG) {
        HWND child;
        logging = 0;
        put_window("init focus", (HWND)wparam);
        put("\r\n");
        for (child = GetWindow(hwnd, GW_CHILD); child != NULL; child = GetWindow(child, 2u)) {
            describe("child", child);
        }
        EndDialog(hwnd, 7);
        return TRUE;
    }
    (void)lparam;
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    char *bytes = (char *)&wc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    watched_by_others = 1;
    put("dlgownclass: start\r\n");
    for (i = 0; i < (int)sizeof wc; i++) {
        bytes[i] = 0;
    }
    wc.proc = bar_proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeBar";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    build();
    line("result", (DWORD)DialogBoxIndirectParamA(GetModuleHandleA(NULL), template_, NULL, dialog_proc, 0));
    put("dlgownclass: end\r\n");
    ExitProcess(42);
}
