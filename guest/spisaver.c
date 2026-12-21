/*
 * スクリーンセーバーの設定 (user32 の SystemParametersInfoA の SPI_GETSCREENSAVEACTIVE 0x10 と SPI_SETSCREENSAVEACTIVE 0x11)。
 * 体験版 b502b06fe9f1 (QLIE) は起動で今の設定を fWinIni 1 (SPIF_UPDATEINIFILE) で読み、uiParam 0・pvParam NULL・fWinIni 2
 * (SPIF_SENDCHANGE) で切る。
 *
 * - 読む操作を fWinIni 0・1・2・3 で呼ぶ (答え、最後のエラー、書いた値)。
 * - 変える操作を fWinIni 0 と 2、uiParam 0・1・5、pvParam の NULL と在る番地で呼び、毎回読み直す。SPIF_UPDATEINIFILE は
 *   利用者の設定をレジストリに書くので使わない。
 * - 変える操作の間に、このスレッドのウィンドウ (隠れた二つ、見える一つ、子、メッセージだけの窓) へ届いたメッセージを書く。
 * 終わりに、始めに読んだ設定へ (通知つきで) 戻す。
 *
 * 各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out, UINT flags);

#define MARK 1234u
#define GET 0x10u
#define SET 0x11u
#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define HWND_MESSAGE ((HWND)-3)

static const char CLASS_NAME[] = "SakeSaver";
static HWND windows[5];
static const char *const names[5] = {"hidden.first", "hidden.second", "visible", "child", "message"};
static int logging;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    int i;
    if (!logging || msg == 0x007Fu || msg >= 0xC000u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("  to ");
    for (i = 0; i < 5; i++) {
        if (windows[i] == hwnd) {
            put(names[i]);
        }
    }
    put(" msg=");
    put_hex(msg);
    put(" wparam=");
    put_hex(wparam);
    put(" lparam=");
    put_hex((DWORD)lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put(" result=");
    put_hex((DWORD)result);
    put("\r\n");
    return result;
}

static void call(const char *name, UINT action, UINT param, DWORD *value, UINT flags) {
    BOOL answer;
    DWORD error;
    SetLastError(MARK);
    answer = SystemParametersInfoA(action, param, value, flags);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    if (value != NULL) {
        put(" value=");
        put_hex(*value);
    }
    put("\r\n");
}

static void get(const char *name, UINT flags) {
    DWORD value = 0xEEEEEEEEu;
    call(name, GET, 0, &value, flags);
}

static void drain(const char *name) {
    MSG msg;
    int count = 0;
    logging = 1;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == 0x001Au) {
            count++;
        }
        DispatchMessageA(&msg);
    }
    logging = 0;
    line(name, (DWORD)count);
}

static void set(const char *name, UINT param, DWORD *value, UINT flags) {
    logging = 1;
    call(name, SET, param, value, flags);
    logging = 0;
    get("  then", 0);
}

void entry(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, CLASS_NAME};
    MSG msg;
    DWORD before = 1;
    DWORD other = 0x55u;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("spisaver: start\r\n");
    get("get.first", 1);
    get("get.0", 0);
    get("get.1", 1);
    get("get.2", 2);
    get("get.3", 3);
    call("get.null", GET, 0, NULL, 0);
    SystemParametersInfoA(GET, 0, &before, 0);

    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    windows[0] = CreateWindowExA(0, CLASS_NAME, "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    windows[1] = CreateWindowExA(0, CLASS_NAME, "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    windows[2] = CreateWindowExA(0, CLASS_NAME, "", WS_POPUP | WS_VISIBLE, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    windows[3] = CreateWindowExA(0, CLASS_NAME, "", WS_CHILD, 0, 0, 5, 5, windows[0], NULL, wc.instance, NULL);
    windows[4] = CreateWindowExA(0, CLASS_NAME, "", 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, wc.instance, NULL);
    for (i = 0; i < 5; i++) {
        put(names[i]);
        line(".ok", windows[i] != NULL);
    }
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }

    set("set.0.send", 0, NULL, 2);
    set("set.0.again.send", 0, NULL, 2);
    set("set.1.send", 1, NULL, 2);
    set("set.0.quiet", 0, NULL, 0);
    set("set.5.quiet", 5, NULL, 0);
    set("set.0.out", 0, &other, 0);
    set("set.0.out.send", 0, &other, 2);
    drain("drain");
    set("restore", before, NULL, 2);
    drain("drain.after");
    put("spisaver: exit\r\n");
    ExitProcess(42);
}
