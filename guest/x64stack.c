/*
 * x64 のスレッドのスタックの範囲と、溢れの例外の処理に残す大きさ (rg.exe はスレッドの初めに SetThreadStackGuarantee を呼ぶ)。
 *
 * - limits: GetCurrentThreadStackLimits の範囲の大きさと、局所の変数がその中にあるか。
 * - guarantee: 呼んだ答え、場所に書かれた前の保証、最後のエラー (前に MARK にする)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long long QWORD;

IMPORT void WINAPI GetCurrentThreadStackLimits(QWORD *low, QWORD *high);
IMPORT BOOL WINAPI SetThreadStackGuarantee(DWORD *size);

#define MARK 1234u

static void guarantee(const char *name, DWORD asked) {
    DWORD size = asked;
    BOOL done;
    SetLastError(MARK);
    done = SetThreadStackGuarantee(&size);
    put(name);
    put("=");
    put_hex((DWORD)done);
    put(" before=");
    put_hex(size);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void show(void) {
    QWORD low = 0, high = 0;
    volatile char local = 0;
    GetCurrentThreadStackLimits(&low, &high);
    line("limits.size", (DWORD)(high - low));
    line("limits.local_inside", (QWORD)&local >= low && (QWORD)&local < high);
    guarantee("guarantee.query", 0);
    guarantee("guarantee.set", 0x5000);
    guarantee("guarantee.query", 0);
    guarantee("guarantee.smaller", 0x1000);
    guarantee("guarantee.after", 0);
    guarantee("guarantee.whole", (DWORD)(high - low));
}

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    show();
    return 7;
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64stack: start\r\n");
    show();
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    line("wait", WaitForSingleObject(thread, INFINITE));
    CloseHandle(thread);
    put("x64stack: end\r\n");
    ExitProcess(42);
}
