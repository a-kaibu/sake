/*
 * x64 のファイバーごとの記憶域 (FlsAlloc・FlsGetValue・FlsSetValue・FlsFree) と、関数が呼び返す手続きの縦断シナリオ:
 *
 * - 値は 64 ビット。C の実行時は、作りかけの印に幅いっぱいの -1 を置く。
 * - 後始末の関数は x64 の呼び出し規約で呼ばれる (引数は RCX、スタックは 16 の倍数)。
 * - 後始末の関数の中で関数を呼べ、残した最後のエラーは FlsFree の後にも見える。
 * - 後始末の関数は、FlsFree を呼んだスレッド、終わるスレッド、プロセスの終わりのスレッドで呼ばれる。
 */
#include "out.h"

typedef unsigned long long QWORD;
typedef void(WINAPI *FLS_CALLBACK)(void *value);

IMPORT DWORD WINAPI FlsAlloc(FLS_CALLBACK callback);
IMPORT void *WINAPI FlsGetValue(DWORD index);
IMPORT void *WINAPI FlsGetValue2(DWORD index);
IMPORT BOOL WINAPI FlsSetValue(DWORD index, void *value);
IMPORT BOOL WINAPI FlsFree(DWORD index);

#define MARK 1234u
#define FIRST_VALUE 0x123456789ABCDEF0ull
#define SECOND_VALUE 0xFEDCBA9800000000ull

static DWORD main_thread;
static DWORD inner, thread_index;

static void line64(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(":");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void bool_line(const char *name, BOOL got) {
    line64(name, (QWORD)(DWORD)got);
}

/* 呼ばれたときのスタックは、戻り先を積む前に 16 の倍数。 */
static DWORD aligned(const void *frame) {
    return ((QWORD)frame & 15u) == 0;
}

static void called(const char *name, void *value, const void *frame) {
    line64(name, (QWORD)value);
    line("  aligned", aligned(frame));
    line("  on_main", GetCurrentThreadId() == main_thread);
}

static void WINAPI inner_cleanup(void *value) {
    called("inner.cleanup", value, __builtin_frame_address(0));
    SetLastError(0x77u);
}

static void WINAPI outer_cleanup(void *value) {
    called("outer.cleanup", value, __builtin_frame_address(0));
    SetLastError(0x55u);
}

static void WINAPI thread_cleanup(void *value) {
    called("thread.cleanup", value, __builtin_frame_address(0));
}

static void WINAPI exit_cleanup(void *value) {
    called("exit.cleanup", value, __builtin_frame_address(0));
}

static DWORD WINAPI returns(void *parameter) {
    line64("thread.fresh", (QWORD)FlsGetValue(thread_index));
    bool_line("thread.set", FlsSetValue(thread_index, (void *)*(const QWORD *)parameter));
    return 5;
}

static DWORD WINAPI exits(void *parameter) {
    FlsSetValue(thread_index, (void *)*(const QWORD *)parameter);
    ExitThread(6);
}

static void run(const char *name, DWORD(WINAPI *start)(void *), QWORD value) {
    HANDLE thread = CreateThread(NULL, 0, start, &value, 0, NULL);
    line(name, WaitForSingleObject(thread, 0xFFFFFFFFu));
    CloseHandle(thread);
}

void entry(void) {
    DWORD outer, plain, last;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    main_thread = GetCurrentThreadId();
    put("x64fls: start\r\n");

    outer = FlsAlloc(outer_cleanup);
    inner = FlsAlloc(inner_cleanup);
    plain = FlsAlloc(NULL);
    line("alloc.distinct", outer != inner && inner != plain && outer != plain);

    SetLastError(MARK);
    line64("get.fresh", (QWORD)FlsGetValue(outer));
    SetLastError(MARK);
    bool_line("set.all_ones", FlsSetValue(outer, (void *)~0ull));
    SetLastError(MARK);
    line64("get.all_ones", (QWORD)FlsGetValue(outer));
    FlsSetValue(outer, (void *)FIRST_VALUE);
    FlsSetValue(inner, (void *)SECOND_VALUE);
    line64("get.outer", (QWORD)FlsGetValue(outer));
    SetLastError(MARK);
    line64("get2.outer", (QWORD)FlsGetValue2(outer));
    line64("get.inner", (QWORD)FlsGetValue(inner));
    line64("get.plain", (QWORD)FlsGetValue(plain));

    SetLastError(MARK);
    bool_line("free.outer", FlsFree(outer));
    SetLastError(MARK);
    bool_line("free.inner", FlsFree(inner));
    SetLastError(MARK);
    bool_line("free.again", FlsFree(outer));
    FlsSetValue(plain, (void *)FIRST_VALUE);
    SetLastError(MARK);
    bool_line("free.plain", FlsFree(plain));
    SetLastError(MARK);
    line64("get.outside", (QWORD)FlsGetValue(0x0FFFFFFFu));
    SetLastError(MARK);
    line64("get2.outside", (QWORD)FlsGetValue2(0x0FFFFFFFu));
    SetLastError(MARK);
    bool_line("set.outside", FlsSetValue(0x0FFFFFFFu, (void *)1));

    thread_index = FlsAlloc(thread_cleanup);
    run("thread.returns", returns, SECOND_VALUE);
    run("thread.exits", exits, FIRST_VALUE);

    last = FlsAlloc(exit_cleanup);
    FlsSetValue(last, (void *)FIRST_VALUE);
    put("x64fls: exit\r\n");
    ExitProcess(42);
}
