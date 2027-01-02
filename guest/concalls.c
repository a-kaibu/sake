/*
 * コンソールの入力の関数 (ReadConsoleInput など) をコンソールでないハンドルへ呼んだ答えと、コンソールの付け外し (AllocConsole・
 * FreeConsole・AttachConsole)。一行は `名前.番号=答え error=最後のエラー (前に 1234)` と書かれた値。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT BOOL WINAPI ReadConsoleInputA(HANDLE console, void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI ReadConsoleInputW(HANDLE console, void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI PeekConsoleInputA(HANDLE console, void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI PeekConsoleInputW(HANDLE console, void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI WriteConsoleInputA(HANDLE console, const void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI WriteConsoleInputW(HANDLE console, const void *records, DWORD length, DWORD *count);
IMPORT BOOL WINAPI FillConsoleOutputCharacterA(HANDLE console, char character, DWORD length, DWORD coord, DWORD *count);
IMPORT BOOL WINAPI FillConsoleOutputCharacterW(HANDLE console, WCHAR16 character, DWORD length, DWORD coord, DWORD *count);
IMPORT BOOL WINAPI FillConsoleOutputAttribute(HANDLE console, WCHAR16 attribute, DWORD length, DWORD coord, DWORD *count);
IMPORT BOOL WINAPI GetConsoleCursorInfo(HANDLE console, void *info);
IMPORT BOOL WINAPI SetConsoleCursorInfo(HANDLE console, const void *info);
IMPORT BOOL WINAPI GetConsoleMode(HANDLE console, DWORD *mode);
IMPORT BOOL WINAPI AllocConsole(void);
IMPORT BOOL WINAPI FreeConsole(void);
IMPORT BOOL WINAPI AttachConsole(DWORD process);
IMPORT BOOL WINAPI SetConsoleCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleOutputCP(DWORD page);
IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
IMPORT DWORD WINAPI GetConsoleTitleW(WCHAR16 *title, DWORD size);
IMPORT BOOL WINAPI SetConsoleTitleW(const WCHAR16 *title);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR16 *name, DWORD size);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, void *attributes, DWORD size);

#define MARK 1234u
#define KEPT 0x77777777u

static DWORD room[64];
static DWORD counted;

static void fill(void) {
    int i;
    for (i = 0; i < 64; i++) {
        room[i] = KEPT;
    }
    counted = KEPT;
    SetLastError(MARK);
}

static void report(const char *name, DWORD index, BOOL got) {
    DWORD error = GetLastError();
    DWORD changed = 0;
    int i;
    for (i = 0; i < 64; i++) {
        changed += room[i] != KEPT;
    }
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" changed=");
    put_hex(changed);
    put(" count=");
    put_hex(counted);
    put("\r\n");
}

#define CALL(name, index, expression)        \
    do {                                     \
        BOOL got;                            \
        fill();                              \
        got = (expression);                  \
        report(name, index, got);            \
    } while (0)

static void every(DWORD i, HANDLE handle) {
    CALL("readA", i, ReadConsoleInputA(handle, room, 4, &counted));
    CALL("readW", i, ReadConsoleInputW(handle, room, 4, &counted));
    CALL("peekA", i, PeekConsoleInputA(handle, room, 4, &counted));
    CALL("peekW", i, PeekConsoleInputW(handle, room, 4, &counted));
    CALL("writeA", i, WriteConsoleInputA(handle, room, 0, &counted));
    CALL("writeW", i, WriteConsoleInputW(handle, room, 0, &counted));
    CALL("fillA", i, FillConsoleOutputCharacterA(handle, 'x', 4, 0, &counted));
    CALL("fillW", i, FillConsoleOutputCharacterW(handle, 'x', 4, 0, &counted));
    CALL("fillAttr", i, FillConsoleOutputAttribute(handle, 7, 4, 0, &counted));
    CALL("cursorGet", i, GetConsoleCursorInfo(handle, room));
    CALL("cursorSet", i, SetConsoleCursorInfo(handle, room));
}

static void state(DWORD index) {
    static WCHAR16 title[64];
    DWORD input, output, length, mode = KEPT;
    SetLastError(MARK);
    input = GetConsoleCP();
    output = GetConsoleOutputCP();
    length = GetConsoleTitleW(title, 64);
    put("state.");
    put_hex(index);
    put(" cp=");
    put_hex(input);
    put(" ocp=");
    put_hex(output);
    put(" title=");
    put_hex(length != 0);
    put(" out=");
    put_hex(GetStdHandle(STD_OUTPUT_HANDLE) == out);
    SetLastError(MARK);
    put(" mode=");
    put_hex((DWORD)GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mode));
    put("\r\n");
}

static void attach(void) {
    DWORD own = GetCurrentProcessId();
    static WCHAR16 module[260], title[260];
    DWORD length, got, i, same = 1;
    SetConsoleCP(437);
    SetConsoleOutputCP(437);
    CALL("alloc", 0, AllocConsole());
    CALL("attach", 0, AttachConsole(own));
    CALL("attach", 1, AttachConsole((DWORD)-1));
    CALL("attach", 2, AttachConsole(0xFFFFFFF0u));
    state(0);
    CALL("free", 0, FreeConsole());
    state(1);
    CALL("free", 1, FreeConsole());
    CALL("attach", 3, AttachConsole(own));
    CALL("attach", 4, AttachConsole(0xFFFFFFF0u));
    CALL("alloc", 1, AllocConsole());
    state(2);
    length = GetModuleFileNameW(NULL, module, 260);
    got = GetConsoleTitleW(title, 260);
    for (i = 0; i < length && i < 260; i++) {
        same &= title[i] == module[i];
    }
    put("fresh.title=");
    put_hex(got == length && same);
    put("\r\n");
    SetConsoleTitleW((const WCHAR16 *)u"kept");
    CALL("alloc", 2, AllocConsole());
    CALL("free", 2, FreeConsole());
    CALL("alloc", 3, AllocConsole());
    got = GetConsoleTitleW(title, 260);
    put("again.title=");
    put_hex(got == 4);
    put("\r\n");
    state(3);
}

void entry(void) {
    HANDLE read = NULL, write = NULL, made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("concalls: start\r\n");
    CreatePipe(&read, &write, NULL, 0);
    every(0, GetStdHandle((DWORD)-10));
    every(1, read);
    every(2, write);
    made = CreateFileA("concalls.tmp", 0xC0000000u, 0, NULL, 2, 0x04000000u, NULL);
    every(3, made);
    every(4, CreateFileA("NUL", 0xC0000000u, 0, NULL, 3, 0, NULL));
    every(5, (HANDLE)0x1234);
    every(6, NULL);
    attach();
    ExitProcess(42);
}
