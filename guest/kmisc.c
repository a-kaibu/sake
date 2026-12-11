/*
 * kernel32 の小さな状態の縦断シナリオ: SetErrorMode が返す前の値と、初期の値、
 * 任意のフラグをそのまま覚えること、最後のエラーを変えないこと。
 *
 * sake でも Windows 実機でも同じ実行ファイルを動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "win.h"

IMPORT DWORD WINAPI SetErrorMode(DWORD mode);

void entry(void) {
    DWORD first;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("kmisc: start\r\n");
    SetLastError(1234);
    first = SetErrorMode(0);
    line("errmode.initial_error", GetLastError());
    (void)first;
    line("errmode.after_zero", SetErrorMode(1));
    line("errmode.after_one", SetErrorMode(0x8003));
    line("errmode.after_big", SetErrorMode(0));
    line("errmode.final_error", GetLastError());
    line("errmode.reread", SetErrorMode(2));
    put("kmisc: done\r\n");
    ExitProcess(42);
}
