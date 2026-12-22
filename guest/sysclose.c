/*
 * 隠れたウィンドウへの WM_SYSCOMMAND の DefWindowProcA: 閉じる番号 (SC_CLOSE、下位の 4 ビットを変えた番号) と、システムの番号でない番号が
 * 送るメッセージ・答え・最後のエラー。
 *
 * - 様式: 題名の欄とシステムメニューのあるウィンドウ (full)、システムメニューの無いウィンドウ (bare)、クラスが CS_NOCLOSE のウィンドウ (kept)。
 * - 状態: 無効なウィンドウ (disabled)、マウスを捕まえている間 (captured)、GetSystemMenu で取り出して SC_CLOSE を灰色にした・消した後 (gray・gone)。
 * - 手続きは WM_CLOSE に 7 を返す。最後の destroy だけは既定の処理へ渡す。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);

#define MARK 1234u
#define FULL 0x00CF0000u
#define BARE 0x00C00000u
#define SYSCOMMAND 0x0112u
#define CLOSE 0x0010u

static int recording;
static int passing;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (recording) {
        put("  got msg=");
        put_hex(msg);
        put(" w=");
        put_hex(wparam);
        put(" l=");
        put_hex((DWORD)lparam);
        put("\r\n");
        if (msg == CLOSE && !passing) {
            return 7;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void ask(const char *name, HWND hwnd, WPARAM wparam, LPARAM lparam) {
    LRESULT answer;
    DWORD error;
    put(name);
    put("\r\n");
    recording = 1;
    SetLastError(MARK);
    answer = DefWindowProcA(hwnd, SYSCOMMAND, wparam, lparam);
    error = GetLastError();
    recording = 0;
    line("  ret", (DWORD)answer);
    line("  error", error);
}

static HWND made(const char *name, DWORD style) {
    return CreateWindowExA(0, name, "close", style, 0, 0, 320, 240, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    static WNDCLASSA wc;
    HWND full;
    HWND bare;
    HWND kept;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeSysClose";
    line("class", RegisterClassA(&wc) != 0);
    wc.style = 0x0200u;
    wc.class_name = "SakeSysKept";
    line("class.kept", RegisterClassA(&wc) != 0);
    full = made("SakeSysClose", FULL);
    bare = made("SakeSysClose", BARE);
    kept = made("SakeSysKept", FULL);
    line("windows", full != NULL && bare != NULL && kept != NULL);
    ask("full.accel", full, 0xF060u, 0x00010000);
    ask("full.zero", full, 0xF060u, 0);
    ask("full.point", full, 0xF060u, 0x00200010);
    ask("full.low", full, 0xF063u, 0);
    ask("full.lowest", full, 0xF06Fu, 0);
    ask("full.high", full, 0x0001F060u, 0);
    ask("full.own", full, 0x0010u, 0);
    ask("full.unknown", full, 0xF1F0u, 0);
    ask("bare.accel", bare, 0xF060u, 0x00010000);
    ask("kept.accel", kept, 0xF060u, 0x00010000);
    EnableWindow(full, 0);
    ask("disabled.accel", full, 0xF060u, 0x00010000);
    EnableWindow(full, 1);
    SetCapture(bare);
    ask("captured.other", full, 0xF060u, 0x00010000);
    SetCapture(full);
    ask("captured.self", full, 0xF060u, 0x00010000);
    ReleaseCapture();
    EnableMenuItem(GetSystemMenu(full, 0), 0xF060u, 1);
    ask("gray.accel", full, 0xF060u, 0x00010000);
    DeleteMenu(GetSystemMenu(full, 0), 0xF060u, 0);
    ask("gone.accel", full, 0xF060u, 0x00010000);
    passing = 1;
    ask("destroy", full, 0xF060u, 0x00010000);
    line("  alive", (DWORD)IsWindow(full));
    put("sysclose: exit\r\n");
    ExitProcess(42);
}
