/*
 * IsWow64Process (kernel32)。体験版 c02c の Inno Setup の子 trial.tmp は GetProcAddress で IsWow64Process を引き、自分のプロセスが
 * 64 ビットの Windows の 32 ビットのプロセス (WOW64) かを問う。
 *
 * 自分のプロセスの疑似ハンドル (2 回)、OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) で開いた自分のプロセスのハンドル、NULL の
 * ハンドルについて、答え・書いた値 (前を 0xCDCDCDCD で埋める)・最後のエラー (呼ぶ前に 1234 にする) を書く。
 */
#include "out.h"

IMPORT BOOL WINAPI IsWow64Process(HANDLE process, BOOL *wow64);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD pid);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define MARK 1234u
#define PROCESS_QUERY_LIMITED_INFORMATION 0x1000u

static void ask(const char *name, HANDLE process) {
    BOOL wow64 = (BOOL)0xCDCDCDCDu;
    BOOL got;
    SetLastError(MARK);
    got = IsWow64Process(process, &wow64);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" wow64=");
    put_hex((DWORD)wow64);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE opened;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wow64: start\r\n");
    ask("pseudo", GetCurrentProcess());
    ask("pseudo.again", GetCurrentProcess());
    opened = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, GetCurrentProcessId());
    line("opened", opened != NULL);
    if (opened != NULL) {
        ask("opened", opened);
        CloseHandle(opened);
    }
    ask("null", NULL);
    put("wow64: end\r\n");
    ExitProcess(42);
}
