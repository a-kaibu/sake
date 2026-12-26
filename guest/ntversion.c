/*
 * ntdll の RtlGetNtVersionNumbers。実行ファイルの manifest によらない版を返し、NULL の入れ物は飛ばす。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT void WINAPI RtlGetNtVersionNumbers(DWORD *major, DWORD *minor, DWORD *build);

#define MARK 1234u

void entry(void) {
    DWORD major = 0;
    DWORD minor = 9;
    DWORD build = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ntversion: start\r\n");
    SetLastError(MARK);
    RtlGetNtVersionNumbers(&major, &minor, &build);
    line("error", GetLastError());
    line("major", major);
    line("minor", minor);
    line("build", build);
    major = 0;
    RtlGetNtVersionNumbers(&major, NULL, NULL);
    line("major.only", major);
    RtlGetNtVersionNumbers(NULL, NULL, NULL);
    put("ntversion: end\r\n");
    ExitProcess(42);
}
