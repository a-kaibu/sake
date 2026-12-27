/*
 * 大きいページの最小の大きさ (kernel32 の GetLargePageMinimum)。7-Zip の画面の版 (7zFM.exe) が読み込む。
 * 呼んでも最後のエラーは変わらないかも見る。
 */
#include "out.h"

IMPORT DWORD WINAPI GetLargePageMinimum(void);

#define MARK 1234u

void entry(void) {
    DWORD size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    size = GetLargePageMinimum();
    line("size", size);
    line("error", GetLastError());
    ExitProcess(42);
}
