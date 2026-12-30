/*
 * CreateThread の作成のフラグの全てのビットと、スタックの大きさの引数 (体験版 7766 は _beginthreadex に、
 * 決まりの無いフラグ 1 を渡す)。
 *
 * - フラグの 32 ビットの一つずつと、組み合わせ: 作れたか、最後のエラー、ID を書いたか (書かなければ初めの値のまま)、
 *   ResumeThread の返す前の停止の数、スレッドの終了コード。
 * - スタックの大きさと STACK_SIZE_PARAM_IS_A_RESERVATION の有無: 新しいスレッドのスタックの予約の大きさ
 *   (スレッド環境の StackBase から、スタックを含む領域の確保の初めまで)。作れなければ最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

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
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI VirtualQuery(const void *address, REGION *region, DWORD size);

#define MARK 1234u
#define UNWRITTEN 0x55555555u
#define INFINITE 0xFFFFFFFFu
#define RESERVATION 0x10000u

static HANDLE gate;
static const DWORD MIXED[] = { 0x0, 0x3, 0x5, 0x10001, 0x10004, 0x10005, 0xFFFEFFFB, 0xFFFFFFFF };
static const DWORD STACKS[] = { 0x0, 0x1, 0x1000, 0xF000, 0x10000, 0x10001, 0x40000, 0xFF000, 0xFFFFF, 0x100000, 0x100001, 0x180000, 0x200000,
                                0x210000, 0x7FF00000, 0x80000000, 0xFFFFFFFF };

static DWORD WINAPI waiter(LPVOID parameter) {
    WaitForSingleObject(gate, INFINITE);
    return (DWORD)parameter;
}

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

static void flagged(DWORD flags) {
    DWORD id = UNWRITTEN;
    HANDLE thread;
    ResetEvent(gate);
    SetLastError(MARK);
    thread = CreateThread(NULL, 0, waiter, (LPVOID)77, flags, &id);
    field("flags ", flags);
    field(" made=", thread != NULL);
    field(" error=", GetLastError());
    field(" id=", id == UNWRITTEN ? UNWRITTEN : id != 0);
    if (thread != NULL) {
        field(" resumed=", ResumeThread(thread));
        SetEvent(gate);
        field(" code=", ended(thread));
    }
    put("\r\n");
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
    put("threadflags: start\r\n");
    gate = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (i = 0; i < 32; i++) {
        flagged(1u << i);
    }
    for (i = 0; i < sizeof(MIXED) / sizeof(MIXED[0]); i++) {
        flagged(MIXED[i]);
    }
    for (i = 0; i < sizeof(STACKS) / sizeof(STACKS[0]); i++) {
        sized(STACKS[i], 0);
        sized(STACKS[i], RESERVATION);
    }
    put("threadflags: end\r\n");
    ExitProcess(42);
}
