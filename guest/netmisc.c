/*
 * 体験版 35b2 の Unity が使う、装置とプロキシの設定の小さい関数の縦断シナリオ (hid の HidD_GetHidGuid・kernel32 の CancelIo・
 * winmm の waveInGetNumDevs・winhttp の WinHttpGetIEProxyConfigForCurrentUser)。プロキシの文字列は書かず、NULL かだけを書く。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct { BOOL detect; unsigned short *url, *proxy, *bypass; } PROXY;

IMPORT void WINAPI HidD_GetHidGuid(DWORD *guid);
IMPORT BOOL WINAPI CancelIo(HANDLE file);
IMPORT DWORD WINAPI waveInGetNumDevs(void);
IMPORT BOOL WINAPI WinHttpGetIEProxyConfigForCurrentUser(PROXY *config);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signaled, LPCSTR name);

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

void entry(void) {
    DWORD guid[4] = {0, 0, 0, 0};
    PROXY proxy;
    HANDLE file, event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("netmisc: start\r\n");
    SetLastError(1234u);
    HidD_GetHidGuid(guid);
    result("hid", guid[0]);
    line("  1", guid[1]);
    line("  2", guid[2]);
    line("  3", guid[3]);
    file = CreateFileA("netmisc.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    SetLastError(1234u);
    result("cancel.file", (DWORD)CancelIo(file));
    CloseHandle(file);
    DeleteFileA("netmisc.tmp");
    SetLastError(1234u);
    result("cancel.null", (DWORD)CancelIo(NULL));
    result("cancel.invalid", (DWORD)CancelIo(INVALID_HANDLE_VALUE));
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    SetLastError(1234u);
    result("cancel.event", (DWORD)CancelIo(event));
    result("wavein.small", waveInGetNumDevs() < 100);
    result("wavein.again", waveInGetNumDevs() < 100);
    proxy.detect = 77;
    proxy.url = proxy.proxy = proxy.bypass = (unsigned short *)1;
    result("proxy", (DWORD)WinHttpGetIEProxyConfigForCurrentUser(&proxy));
    line("  detect", (DWORD)proxy.detect);
    line("  url", proxy.url != NULL);
    line("  proxy", proxy.proxy != NULL);
    line("  bypass", proxy.bypass != NULL);
    result("proxy.again", (DWORD)WinHttpGetIEProxyConfigForCurrentUser(&proxy));
    result("proxy.null", (DWORD)WinHttpGetIEProxyConfigForCurrentUser(NULL));
    put("netmisc: end\r\n");
    ExitProcess(42);
}
