/*
 * CreateThread のスタックの大きさの引数と、実行ファイルのヘッダのスタックの予約 0x180000・確定 0x20000 の関係。
 * 既定のヘッダ (予約 0x100000・確定 0x1000) は guest/threadflags.c。
 *
 * - 新しいスレッドのスタックの予約の大きさ (スレッド環境の StackBase から、スタックを含む領域の確保の初めまで)。初めの行は最初のスレッド。
 * - 確定・予約の大きさの前後、1 MiB の境の前後、利用者の範囲に入らない大きさの境の前後。作れなければ最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

__asm__(".section .drectve,\"yn\"\n"
        ".ascii \" /stack:0x180000,0x20000\"\n"
        ".text\n");

typedef struct {
    void *base;
    void *allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} REGION;

IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT DWORD WINAPI VirtualQuery(const void *address, REGION *region, DWORD size);

#define MARK 1234u
#define INFINITE 0xFFFFFFFFu
#define RESERVATION 0x10000u

static const DWORD STACKS[] = { 0x0, 0x1, 0x1000, 0x1FFFF, 0x20000, 0x20001, 0x30000, 0x30001, 0x17FFFF, 0x180000, 0x180001, 0x200000, 0x200001,
                                0x7FDFFFFF, 0x7FE00000, 0x7FE00001, 0x7FEFFFFF, 0x7FF00001, 0x7FFDFFFF, 0x7FFE0000, 0x7FFE0001, 0x7FFEFFFF,
                                0x7FFF0000, 0x7FFF0001, 0x7FFFFFFF, 0x80000000 };

/* 自分のスタックの予約の大きさ。 */
static DWORD WINAPI measure(LPVOID parameter) {
    REGION region = {0};
    DWORD top;
    (void)parameter;
    __asm__ volatile("movl %%fs:4, %0" : "=r"(top));
    VirtualQuery(&region, &region, sizeof(region));
    return top - (DWORD)region.allocation;
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static DWORD ended(HANDLE thread) {
    DWORD code = 0;
    WaitForSingleObject(thread, INFINITE);
    GetExitCodeThread(thread, &code);
    CloseHandle(thread);
    return code;
}

static void sized(DWORD stack, DWORD flags) {
    HANDLE thread;
    SetLastError(MARK);
    thread = CreateThread(NULL, stack, measure, NULL, flags, NULL);
    field("stack ", stack);
    field(" flags=", flags);
    if (thread != NULL) {
        field(" reserved=", ended(thread));
    } else {
        field(" error=", GetLastError());
    }
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("threadstack: start\r\n");
    line("first", measure(NULL));
    for (i = 0; i < sizeof(STACKS) / sizeof(STACKS[0]); i++) {
        sized(STACKS[i], 0);
        sized(STACKS[i], RESERVATION);
    }
    put("threadstack: end\r\n");
    ExitProcess(42);
}
