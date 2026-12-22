/*
 * Unity 5.6 のプレイヤーがウィンドウを作り、置き、見せ、前面にする順 (体験版 35b2 の VBB.exe) の縦断シナリオ。
 *
 * クラスは CS_VREDRAW | CS_HREDRAW | CS_DBLCLKS | CS_OWNDC で背景のブラシが無く、様式は 0x00CA0000 (最大化の箱が無い題名つき)。手続きは
 * WM_WINDOWPOSCHANGING を既定の処理に渡さず 0 を、WM_ERASEBKGND は 1 を返し、WM_PAINT は ValidateRect だけで答える。
 *
 * - move.*: 隠れたウィンドウを SWP_NOSIZE | SWP_NOZORDER | SWP_NOREDRAW | SWP_NOACTIVATE で動かす (画面の左上へ、同じ所へ、他の所へ)。
 * - raw.*・notice.*: 生の入力と装置の知らせの登録。
 * - style.*: 同じ様式を書く SetWindowLongA。
 * - show.*: SetWindowPos(HWND_NOTOPMOST、SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS) で大きさを変えて見せる。
 * - front.*: SetForegroundWindow。同じ呼び出しの二度目も。
 * - default.*: 見えるウィンドウの ShowWindow(SW_SHOWDEFAULT)。
 * - pump.*: たまったメッセージ。WM_PAINT は一度だけ来る。
 * - again.*: 前面のまま、もう一度 show と同じ SetWindowPos (同じ所・違う大きさ)。
 *
 * 既定の置き場は画面で変わるので、作った直後の長方形は書かない。
 */
#include "unity.h"

IMPORT BOOL WINAPI SetWindowTextW(HWND hwnd, LPCWSTR text);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI RegisterRawInputDevices(const void *devices, UINT count, UINT size);

static void raw_mouse(const char *name, HWND window) {
    DWORD device[3] = {0x00020001u, 0x100u, 0};
    device[2] = (DWORD)window;
    call_begin(name);
    call_end(name, (DWORD)RegisterRawInputDevices(device, 1, sizeof(device)));
}

void entry(void) {
    static const WCHAR TITLE[] = {0x30D6, 0x30EC, 0x30A4, 0x30F4, 0};
    RECT rect = {0, 0, 1024, 720};
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("unitywin: start\r\n");
    window = open_window();
    call_begin("title");
    call_end("title", (DWORD)SetWindowTextW(window, TITLE));
    call_begin("data");
    call_end("data", (DWORD)SetWindowLongA(window, GWL_USERDATA, 1));
    place("move.first", window, NULL, 0, 0, 0, 0, SWP_SLIDE);
    place("move.same", window, NULL, 0, 0, 0, 0, SWP_SLIDE);
    place("move.away", window, NULL, 40, 60, 0, 0, SWP_SLIDE);
    raw_mouse("raw.first", window);
    call_begin("style");
    call_end("style", (DWORD)SetWindowLongA(window, GWL_STYLE, GetWindowLongA(window, GWL_STYLE)));
    call_begin("adjust");
    call_end("adjust", (DWORD)AdjustWindowRectEx(&rect, (DWORD)GetWindowLongA(window, GWL_STYLE), FALSE, 0));
    put_rect("adjust", &rect);
    put("\r\n");
    place("show", window, HWND_TOPLESS, 0, 8, rect.right - rect.left, rect.bottom - rect.top, SWP_REVEAL);
    call_begin("front");
    call_end("front", (DWORD)SetForegroundWindow(window));
    state("front", window);
    call_begin("front.again");
    call_end("front.again", (DWORD)SetForegroundWindow(window));
    raw_mouse("raw.again", window);
    call_begin("default");
    call_end("default", (DWORD)ShowWindow(window, SW_SHOWDEFAULT));
    state("default", window);
    drain();
    state("pumped", window);
    place("again.same", window, HWND_TOPLESS, 0, 8, rect.right - rect.left, rect.bottom - rect.top, SWP_REVEAL);
    drain();
    place("again.small", window, HWND_TOPLESS, 0, 8, 640, 480, SWP_REVEAL);
    drain();
    state("last", window);
    put("unitywin: end\r\n");
    ExitProcess(42);
}
