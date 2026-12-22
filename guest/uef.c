/*
 * 未処理の例外の関数を C のランタイムの式から呼ぶ縦断シナリオ (kernel32 の UnhandledExceptionFilter)。体験版 0b71 は、
 * わざと NULL を読み、C のランタイムの __except の式が呼ぶ UnhandledExceptionFilter から SetUnhandledExceptionFilter の関数へ
 * 届いて、CONTEXT を直して続ける。
 *
 * SetErrorMode(SEM_NOGPFAULTERRORBOX) の上で、置いた関数が返した値ごとの答え、渡された番地が同じか、置いた関数が無い時の
 * 答えを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "seh.h"

#define MARK 1234u
#define SEM_NOGPFAULTERRORBOX 2u

IMPORT LONG WINAPI UnhandledExceptionFilter(Pointers *pointers);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);

static long returned;
static DWORD calls;
static Pointers *seen;

static long WINAPI filter(Pointers *pointers) {
    calls++;
    seen = pointers;
    return returned;
}

static ExceptionRecord record;
static Context context;
static Pointers pointers;

static void ask(const char *label, DWORD code, long value) {
    LONG result;
    DWORD error;
    returned = value;
    calls = 0;
    seen = NULL;
    record.code = code;
    record.address = (void *)ask;
    pointers.record = &record;
    pointers.context = &context;
    SetLastError(MARK);
    result = UnhandledExceptionFilter(&pointers);
    error = GetLastError();
    put(label);
    put(" result=");
    put_hex((DWORD)result);
    put(" calls=");
    put_hex(calls);
    put(" same=");
    put_hex(seen == &pointers);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    SetUnhandledExceptionFilter(filter);
    ask("execute", 0xC0000094u, 1);
    ask("continue", 0xC0000094u, -1);
    ask("search", 0xC0000094u, 0);
    ask("two", 0xC0000094u, 2);
    ask("minus_two", 0xC0000094u, -2);
    ask("other_code", 0xE0000001u, 1);
    SetUnhandledExceptionFilter(NULL);
    ask("none", 0xC0000094u, 1);
    ExitProcess(42);
}
