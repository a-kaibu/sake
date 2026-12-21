/*
 * 最上位のウィンドウを名前で探す縦断シナリオ (user32 の FindWindowA)。体験版は起動の初めに、自分のクラスと題の
 * ウィンドウが既にあるか (二重起動) を FindWindowA で確かめる。
 *
 * 一つのクラスで隠れた最上位のウィンドウを三つ (題 SakeFindAlpha・SakeFindBeta・空) 作り、クラスと題の組ごとに
 * 見つけたウィンドウ (作ったどれか、0、それ以外) と最後のエラーを書く。クラスの大文字と小文字、題の大文字と小文字、
 * クラスの atom、空の題、題の前の部分だけ、登録していないクラス、壊したウィンドウ。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HWND WINAPI FindWindowA(const char *class_name, const char *window_name);

#define MARK 1234u

static HWND made[3];
static const char *const names[3] = {"alpha", "beta", "empty"};

static LRESULT WINAPI window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void which(HWND found) {
    int i;
    if (found == NULL) {
        put("0");
        return;
    }
    for (i = 0; i < 3; i++) {
        if (found == made[i]) {
            put(names[i]);
            return;
        }
    }
    put("other");
}

static void ask(const char *label, const char *class_name, const char *window_name) {
    HWND found;
    DWORD error;
    SetLastError(MARK);
    found = FindWindowA(class_name, window_name);
    error = GetLastError();
    put("find.");
    put(label);
    put(" found=");
    which(found);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    ATOM atom;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("findwin: start\r\n");
    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFindClass";
    atom = RegisterClassA(&wc);
    made[0] = CreateWindowExA(0, "SakeFindClass", "SakeFindAlpha", WS_POPUP, 0, 0, 10, 10, NULL, NULL, instance, NULL);
    made[1] = CreateWindowExA(0, "SakeFindClass", "SakeFindBeta", WS_POPUP, 0, 0, 10, 10, NULL, NULL, instance, NULL);
    made[2] = CreateWindowExA(0, "SakeFindClass", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, instance, NULL);
    ask("class_title", "SakeFindClass", "SakeFindAlpha");
    ask("class_lower", "sakefindclass", "SakeFindAlpha");
    ask("title_lower", "SakeFindClass", "sakefindalpha");
    ask("title_only", NULL, "SakeFindBeta");
    ask("title_only_upper", NULL, "SAKEFINDBETA");
    ask("class_only", "SakeFindClass", NULL);
    ask("class_atom", (const char *)(DWORD)atom, "SakeFindBeta");
    ask("class_empty_title", "SakeFindClass", "");
    ask("missing_title", "SakeFindClass", "SakeFindGamma");
    ask("missing_title_only", NULL, "SakeFindGamma");
    ask("unregistered_class", "SakeFindNoClass", NULL);
    ask("unregistered_class_title", "SakeFindNoClass", "SakeFindAlpha");
    ask("title_prefix", "SakeFindClass", "SakeFind");
    DestroyWindow(made[2]);
    ask("after_destroy_empty", "SakeFindClass", "");
    ask("after_destroy_class_only", "SakeFindClass", NULL);
    DestroyWindow(made[1]);
    ask("after_destroy_beta", NULL, "SakeFindBeta");
    ask("after_destroy_class_only_again", "SakeFindClass", NULL);
    DestroyWindow(made[0]);
    ask("after_destroy_all", "SakeFindClass", NULL);
    put("findwin: end\r\n");
    ExitProcess(42);
}
