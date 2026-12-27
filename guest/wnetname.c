/*
 * WNetGetUniversalNameA/W (mpr)。道筋の形・段・入れ物の大きさごとの答え、最後のエラー、大きさの出力と、書いた文字列。
 * 機械ごとに違う値は出さない (番地は入れ物の先頭からの位置で書く)。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI WNetGetUniversalNameA(const char *path, DWORD level, void *buffer, DWORD *size);
IMPORT DWORD WINAPI WNetGetUniversalNameW(const WCHAR *path, DWORD level, void *buffer, DWORD *size);

static unsigned char buffer[1024];

/* 入れ物の中の番地は、先頭からの位置と文字列にする。 */
static void pointer(const char *name, const void *at, int wide) {
    const unsigned char *bytes = at;
    char narrow[200];
    DWORD i;
    if (bytes == NULL) {
        put(name);
        put(" null\r\n");
        return;
    }
    if (bytes < buffer || bytes >= buffer + sizeof buffer) {
        put(name);
        put(" outside\r\n");
        return;
    }
    line(name, (DWORD)(bytes - buffer));
    for (i = 0; i < 199; i++) {
        unsigned value = wide ? ((const WCHAR *)at)[i] : bytes[i];
        if (value == 0) {
            break;
        }
        narrow[i] = value < 0x80 ? (char)value : '?';
    }
    narrow[i] = 0;
    put(" [");
    put(narrow);
    put("]\r\n");
}

/* 入れ物に書いた範囲の終わり (埋めた 0xCC でない最後のバイトの次)。 */
static DWORD written(void) {
    DWORD end = sizeof buffer;
    while (end > 0 && buffer[end - 1] == 0xCC) {
        end--;
    }
    return end;
}

static void ask(const char *narrow, DWORD level, DWORD room, int wide, int no_buffer) {
    WCHAR text[200];
    DWORD size = room, status, i;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 0xCC;
    }
    if (narrow != NULL) {
        for (i = 0; narrow[i] != 0 && i < 199; i++) {
            text[i] = (unsigned char)narrow[i];
        }
        text[i] = 0;
    }
    put(wide ? "W " : "A ");
    put(narrow == NULL ? "(null)" : narrow);
    put("\r\n");
    line(" level", level);
    line(" room", room);
    SetLastError(0x1234);
    status = wide ? WNetGetUniversalNameW(narrow == NULL ? NULL : text, level, no_buffer ? NULL : buffer, &size)
                  : WNetGetUniversalNameA(narrow, level, no_buffer ? NULL : buffer, &size);
    line(" status", status);
    line(" error", GetLastError());
    line(" size", size);
    line(" written", written());
    if (status == 0) {
        void **fields = (void **)(void *)buffer;
        pointer(" name", fields[0], wide);
        if (level == 2) {
            pointer(" connection", fields[1], wide);
            pointer(" rest", fields[2], wide);
        }
    }
}

static const char *const PATHS[] = {
    "C:\\Windows",
    "c:\\windows\\notepad.exe",
    "C:\\",
    "C:\\no such\\file",
    "C:",
    "C:Windows",
    "Windows",
    "\\Windows",
    "",
    "D:\\x",
    "Q:\\x",
    "1:\\x",
    "\\\\server\\share\\dir\\file",
    "\\\\server\\share\\",
    "\\\\server\\share",
    "\\\\server",
    "\\\\",
    "//server/share/x",
    "\\\\?\\C:\\Windows",
    "\\\\.\\C:",
    "\\\\localhost\\C$\\Windows",
};

void entry(void) {
    DWORD i, room;
    int wide;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (wide = 0; wide < 2; wide++) {
        for (i = 0; i < sizeof PATHS / sizeof PATHS[0]; i++) {
            ask(PATHS[i], 1, sizeof buffer, wide, 0);
            ask(PATHS[i], 2, sizeof buffer, wide, 0);
        }
        /* 知らない段。 */
        ask("C:\\Windows", 0, sizeof buffer, wide, 0);
        ask("C:\\Windows", 3, sizeof buffer, wide, 0);
        ask("\\\\server\\share\\dir", 0, sizeof buffer, wide, 0);
        ask("\\\\server\\share\\dir", 3, sizeof buffer, wide, 0);
        /* 道筋が無いとき。 */
        ask(NULL, 1, sizeof buffer, wide, 0);
        ask(NULL, 2, sizeof buffer, wide, 0);
        /* 入れ物が小さいとき。 */
        for (room = 0; room <= 96; room += 4) {
            ask("\\\\server\\share\\dir", 1, room, wide, 0);
            ask("\\\\server\\share\\dir", 2, room, wide, 0);
        }
        ask("C:\\Windows", 1, 0, wide, 0);
        ask("\\\\server\\share\\dir", 1, 0, wide, 1);
        ask("C:\\Windows", 1, 0, wide, 1);
    }
    /* 調べる順と、ドライブの文字の形。 */
    for (wide = 0; wide < 2; wide++) {
        ask(NULL, 0, sizeof buffer, wide, 0);
        ask("Windows", 0, sizeof buffer, wide, 0);
        ask("", 3, sizeof buffer, wide, 0);
        ask("Q:", 0, sizeof buffer, wide, 0);
        ask("C", 1, sizeof buffer, wide, 0);
        ask("CC:\\x", 1, sizeof buffer, wide, 0);
        ask("@:\\x", 1, sizeof buffer, wide, 0);
        ask("[:\\x", 1, sizeof buffer, wide, 0);
        ask("z:", 1, sizeof buffer, wide, 0);
        ask("\xc0:\\x", 1, sizeof buffer, wide, 0);
        ask(" C:\\x", 1, sizeof buffer, wide, 0);
    }
    /* 大きさの出力が無いとき。 */
    SetLastError(0x1234);
    line("no size", WNetGetUniversalNameA("C:\\Windows", 1, buffer, NULL));
    line(" error", GetLastError());
    SetLastError(0x1234);
    line("no size unc", WNetGetUniversalNameW(L"\\\\server\\share", 1, buffer, NULL));
    line(" error", GetLastError());
    SetLastError(0x1234);
    line("no size level 3", WNetGetUniversalNameA("C:\\Windows", 3, buffer, NULL));
    line(" error", GetLastError());
    put("finished\r\n");
    ExitProcess(42);
}
