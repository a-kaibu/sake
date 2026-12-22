/* 測るだけ: 本物のコンソールを開いたときの初めの状態。 */
#define NOENTRY
#include "conhandle_body.c"
IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
void entry(void) {
    DWORD share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    HANDLE screen;
    HANDLE keys;
    DWORD mode = 0;
    unsigned short info[12] = {0};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(0x1234);
    screen = CreateFileA("CONOUT$", GENERIC_READ | GENERIC_WRITE, share, NULL, OPEN_EXISTING, 0, NULL);
    line("conout", screen != INVALID_HANDLE_VALUE);
    line(" error", GetLastError());
    SetLastError(0x1234);
    keys = CreateFileA("CONIN$", GENERIC_READ | GENERIC_WRITE, share, NULL, OPEN_EXISTING, 0, NULL);
    line("conin", keys != INVALID_HANDLE_VALUE);
    line(" error", GetLastError());
    line("type.out", GetFileType(screen));
    line("type.in", GetFileType(keys));
    line("mode.out", (DWORD)GetConsoleMode(screen, &mode));
    line(" mode", mode);
    line("mode.in", (DWORD)GetConsoleMode(keys, &mode));
    line(" mode", mode);
    line("info", (DWORD)GetConsoleScreenBufferInfo(screen, info));
    for (i = 0; i < 11; i++) {
        line(" word", info[i]);
    }
    line("cp", GetConsoleCP());
    line("output", GetConsoleOutputCP());
    line("write.w", (DWORD)WriteConsoleW(screen, L"ab", 2, &mode, NULL));
    line(" written", mode);
    SetLastError(0x1234);
    line("write.null", (DWORD)WriteConsoleW(screen, L"ab", 2, NULL, NULL));
    line(" error", GetLastError());
    SetLastError(0x1234);
    line("write.in", (DWORD)WriteConsoleW(keys, L"ab", 2, &mode, NULL));
    line(" error", GetLastError());
    SetLastError(0x1234);
    line("read.out", (DWORD)ReadConsoleW(screen, info, 2, &mode, NULL));
    line(" error", GetLastError());
    SetLastError(0x1234);
    line("attribute", (DWORD)SetConsoleTextAttribute(screen, 0x1F));
    line(" error", GetLastError());
    line("info", (DWORD)GetConsoleScreenBufferInfo(screen, info));
    for (i = 0; i < 11; i++) {
        line(" word", info[i]);
    }
    ExitProcess(42);
}
