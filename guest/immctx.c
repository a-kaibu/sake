/*
 * IME の入力文脈を外す縦断シナリオ (imm32 の ImmGetContext・ImmAssociateContext・ImmReleaseContext)。古い体験版は
 * ウィンドウを作った後で ImmAssociateContext(ウィンドウ, NULL) を呼び、IME を使わせない。
 *
 * - get: ImmGetContext の答えが NULL か、最後のエラー (前に 1234 にする)。
 * - detach: ImmAssociateContext(ウィンドウ, NULL) の答えが NULL か、get の文脈と同じか、最後のエラー。
 * - detach_again: もう一度外す答え。get_detached: 外した後の ImmGetContext。
 * - attach: 前の文脈を付け直す答え。get_attached: 付け直した後の ImmGetContext が前の文脈か。
 * - release・release_again: ImmReleaseContext の答え (.null の欄に書く) と最後のエラー。
 * - null_window: ImmAssociateContext(NULL, NULL) の答えと最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI ImmGetContext(HWND hwnd);
IMPORT BOOL WINAPI ImmReleaseContext(HWND hwnd, HANDLE context);
IMPORT HANDLE WINAPI ImmAssociateContext(HWND hwnd, HANDLE context);

#define MARK 1234u
#define CLASS_NAME "SakeImmCtx"

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void row(const char *name, DWORD null, DWORD same) {
    put(name);
    put(".null=");
    put_hex(null);
    put(" same=");
    put_hex(same);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND hwnd;
    HANDLE context, answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("immctx: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, CLASS_NAME, "imm", 0x80000000u, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    SetLastError(MARK);
    context = ImmGetContext(hwnd);
    row("get", context == NULL, 1);
    SetLastError(MARK);
    answer = ImmAssociateContext(hwnd, NULL);
    row("detach", answer == NULL, answer == context);
    SetLastError(MARK);
    answer = ImmAssociateContext(hwnd, NULL);
    row("detach_again", answer == NULL, answer == context);
    SetLastError(MARK);
    answer = ImmGetContext(hwnd);
    row("get_detached", answer == NULL, answer == context);
    SetLastError(MARK);
    answer = ImmAssociateContext(hwnd, context);
    row("attach", answer == NULL, answer == context);
    SetLastError(MARK);
    answer = ImmGetContext(hwnd);
    row("get_attached", answer == NULL, answer == context);
    SetLastError(MARK);
    row("release", (DWORD)ImmReleaseContext(hwnd, answer), 0);
    SetLastError(MARK);
    row("release_again", (DWORD)ImmReleaseContext(hwnd, context), 0);
    SetLastError(MARK);
    answer = ImmAssociateContext(NULL, NULL);
    row("null_window", answer == NULL, 0);
    DestroyWindow(hwnd);
    put("immctx: exit\r\n");
    ExitProcess(42);
}
