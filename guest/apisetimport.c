/*
 * API の集まりの名前 (api-ms-win-core-synch-l1-2-0) で静的に import した関数の縦断シナリオ。読み込みは名前を kernelbase.dll に
 * 読み替え、値が違えば待たずに戻り、起こす相手がいなくても成功する。
 */
#include "out.h"

IMPORT BOOL WINAPI WaitOnAddress(volatile void *address, void *compare, __SIZE_TYPE__ size, DWORD milliseconds);
IMPORT void WINAPI WakeByAddressSingle(void *address);
IMPORT void WINAPI WakeByAddressAll(void *address);

#define MARK 1234u

static volatile LONG word = 1;

void entry(void) {
    LONG other = 2;
    LONG same = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("apisetimport: start\r\n");
    SetLastError(MARK);
    line("changed", (DWORD)WaitOnAddress(&word, &other, sizeof word, INFINITE));
    line("error", GetLastError());
    SetLastError(MARK);
    line("timeout", (DWORD)WaitOnAddress(&word, &same, sizeof word, 0));
    line("error", GetLastError());
    SetLastError(MARK);
    WakeByAddressSingle((void *)&word);
    line("single.error", GetLastError());
    SetLastError(MARK);
    WakeByAddressAll((void *)&word);
    line("all.error", GetLastError());
    put("apisetimport: end\r\n");
    ExitProcess(42);
}
