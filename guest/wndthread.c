/*
 * ウィンドウの持ち主のスレッドとプロセスの縦断シナリオ (user32 の GetWindowThreadProcessId)。吉里吉里2 は EnumWindows の
 * 呼び返しで、来たウィンドウが自分のプロセスのものかを確かめる。
 *
 * - 自分のスレッドで作ったウィンドウ、別のスレッドで作ったウィンドウ: 答えのスレッドの番号、書いたプロセスの番号、
 *   最後のエラー。プロセスの番号の出力が NULL のとき。
 * - 無いウィンドウ (壊したもの、でたらめな値、NULL): 答え、プロセスの番号の出力、最後のエラー。
 *
 * 番号は実行ごとに違うので、GetCurrentThreadId・GetCurrentProcessId・作ったスレッドの番号と等しいかだけを出す。
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

#define MARK 1234u
#define WS_POPUP 0x80000000u

static HWND other_window;
static DWORD other_thread;
static HANDLE made;
static HANDLE done;

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static DWORD WINAPI maker(LPVOID parameter) {
    (void)parameter;
    other_thread = GetCurrentThreadId();
    other_window = CreateWindowExA(0, "wndthread", "o", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetEvent(made);
    WaitForSingleObject(done, INFINITE);
    DestroyWindow(other_window);
    return 0;
}

static void ask(const char *name, HWND hwnd, DWORD expected_thread, int with_process) {
    DWORD process = 0xEEEEEEEEu;
    DWORD thread;
    SetLastError(MARK);
    thread = GetWindowThreadProcessId(hwnd, with_process ? &process : NULL);
    put(name);
    put(" thread_is_expected=");
    put_hex(thread == expected_thread);
    put(" zero=");
    put_hex(thread == 0);
    put(" error=");
    put_hex(GetLastError());
    put(" process=");
    put_hex(process == 0xEEEEEEEEu ? 0xEEEEEEEEu : process == GetCurrentProcessId() ? 1u : process);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND own;
    HWND gone;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wndthread: start\r\n");
    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "wndthread";
    RegisterClassA(&wc);
    own = CreateWindowExA(0, "wndthread", "w", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    gone = CreateWindowExA(0, "wndthread", "g", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    DestroyWindow(gone);
    made = CreateEventA(NULL, TRUE, FALSE, NULL);
    done = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, maker, NULL, 0, NULL);
    WaitForSingleObject(made, INFINITE);

    ask("own", own, GetCurrentThreadId(), 1);
    ask("own.null_process", own, GetCurrentThreadId(), 0);
    ask("other", other_window, other_thread, 1);
    ask("gone", gone, 0, 1);
    ask("bogus", (HWND)0x00123456u, 0, 1);
    ask("null", NULL, 0, 1);

    SetEvent(done);
    WaitForSingleObject(thread, INFINITE);
    DestroyWindow(own);
    put("wndthread: exit\r\n");
    ExitProcess(42);
}
