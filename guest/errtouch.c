/*
 * スレッドで初めてエラーの情報に触れる呼び出しが最後のエラーを 0 にする条件: 先に COM のどの関数を呼んだか。
 *
 * 行ごとに新しいスレッドで、先に `先の関数` を呼び、印を置いてから SetErrorInfo(0, NULL) を呼ぶ。`行の名前 first=答え!先の関数の後の最後のエラー
 * set=答え!最後のエラー`。印のままなら `!` を書かない。
 */
#include "row.h"

IMPORT long WINAPI SetErrorInfo(DWORD reserved, void *info);
IMPORT long WINAPI GetErrorInfo(DWORD reserved, void **info);
IMPORT long WINAPI OleInitialize(void *reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT long WINAPI CoGetMalloc(DWORD context, void **allocator);
IMPORT long WINAPI CoCreateGuid(DWORD *id);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);

static long nothing(void) { return 0; }
static long init(void) { return CoInitialize(NULL); }
static long uninit(void) { CoUninitialize(); return 0; }
static long init_uninit(void) { CoInitialize(NULL); CoUninitialize(); return 0; }
static long ole(void) { return OleInitialize(NULL); }
static long ole_uninit(void) { OleInitialize(NULL); OleUninitialize(); return 0; }
static long ole_bare(void) { OleUninitialize(); return 0; }
static long allocator(void) { void *got; return CoGetMalloc(1, &got); }
static long guid(void) { DWORD id[4]; return CoCreateGuid(id); }
static long block(void) { return CoTaskMemAlloc(4) == NULL; }
static long refused(void) { return SetErrorInfo(1, NULL); }
static long asked(void) { void *got; return GetErrorInfo(0, &got); }
static long set_init(void) { SetErrorInfo(0, NULL); SetLastError(MARK); return CoInitialize(NULL); }
static long set_ole(void) { SetErrorInfo(0, NULL); SetLastError(MARK); return OleInitialize(NULL); }

typedef struct Case {
    const char *label;
    long (*first)(void);
} Case;

static const Case CASES[14] = {
    {"nothing", nothing}, {"init", init}, {"uninit", uninit}, {"init.uninit", init_uninit}, {"ole", ole}, {"ole.uninit", ole_uninit}, {"ole.bare", ole_bare},
    {"malloc", allocator}, {"guid", guid}, {"block", block}, {"set.reserved", refused}, {"get", asked}, {"set.init", set_init}, {"set.ole", set_ole},
};

static DWORD WINAPI worker(LPVOID given) {
    const Case *row = given;
    long got;
    DWORD error;
    add_text(row->label);
    SetLastError(MARK);
    got = row->first();
    error = GetLastError();
    add_text(" first=");
    add_number((DWORD)got);
    add_error(error);
    SetLastError(MARK);
    got = SetErrorInfo(0, NULL);
    error = GetLastError();
    add_text(" set=");
    add_number((DWORD)got);
    add_error(error);
    finish();
    return 0;
}

void entry(void) {
    unsigned at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("errtouch: start\r\n");
    for (at = 0; at < 14; at++) {
        HANDLE thread = CreateThread(NULL, 0, worker, (void *)&CASES[at], 0, NULL);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        CloseHandle(thread);
    }
    put("errtouch: end\r\n");
    ExitProcess(42);
}
