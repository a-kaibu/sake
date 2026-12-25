/*
 * 最後の CoUninitialize が残す最後のエラーと、oleaut32.dll を読み込んでいるかどうか。
 *
 * 各行は CoInitialize と CoUninitialize の、変わった最後のエラー。before は oleaut32.dll を読み込む前、loaded は読み込んだ後、freed は放した後。
 */
#include "row.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);

static void turn(const char *label) {
    DWORD error;
    long got;
    add_text(label);
    SetLastError(MARK);
    got = CoInitialize(NULL);
    error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
    SetLastError(MARK);
    CoUninitialize();
    error = GetLastError();
    add_text(" uninit");
    add_error(error);
    finish();
}

void entry(void) {
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comlast: start\r\n");
    turn("before");
    turn("before");
    module = LoadLibraryA("oleaut32.dll");
    turn("loaded");
    turn("loaded");
    FreeLibrary(module);
    turn("freed");
    put("comlast: end\r\n");
    ExitProcess(42);
}
