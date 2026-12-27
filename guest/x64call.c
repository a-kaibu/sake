/*
 * x64 (PE32+) から Win32 の関数を呼ぶ: 入口に着いたときのレジスタとスレッド環境、引数と答えの幅 (符号、ハンドル、64 ビットの整数、
 * 幅で形の変わる構造体、ハンドルの並び)、最後のエラー、スレッドごとの記憶域。
 */
#include "out.h"

typedef unsigned long long QWORD;

typedef struct {
    DWORD cb;
    char *reserved;
    char *desktop;
    char *title;
    DWORD x, y, width, height, columns, rows, fill, flags;
    unsigned short show;
    unsigned short reserved_bytes;
    unsigned char *reserved_data;
    HANDLE input, output, error;
} STARTUPINFO;
_Static_assert(sizeof(STARTUPINFO) == 104, "STARTUPINFOA の大きさ");

IMPORT const unsigned short *WINAPI GetCommandLineW(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, SIZE_T size, DWORD protect, DWORD *old);
IMPORT QWORD WINAPI GetTickCount64(void);
IMPORT DWORD WINAPI WTSGetActiveConsoleSessionId(void);
IMPORT BOOL WINAPI CredIsMarshaledCredentialA(const char *marshaled);
IMPORT BOOL WINAPI CredIsMarshaledCredentialW(const unsigned short *marshaled);
IMPORT BOOL WINAPI CredGetSessionTypes(DWORD count, DWORD *persists);
IMPORT void WINAPI CredFree(void *buffer);
IMPORT BOOL WINAPI ProcessIdToSessionId(DWORD process, DWORD *session);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT HANDLE WINAPI CreateEventW(LPVOID security, BOOL manual, BOOL initial, const unsigned short *name);
IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *position, DWORD method);
IMPORT int WINAPI MultiByteToWideChar(DWORD page, DWORD flags, LPCSTR text, int length, unsigned short *out, int size);
IMPORT int WINAPI WideCharToMultiByte(DWORD page, DWORD flags, const unsigned short *text, int length, char *out, int size, LPCSTR fallback, BOOL *used);
IMPORT void WINAPI GetStartupInfoA(STARTUPINFO *info);
IMPORT void WINAPI GetStartupInfoW(STARTUPINFO *info);
IMPORT int WINAPI MulDiv(int number, int numerator, int denominator);
IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI QueryPerformanceCounter(LONGLONG *count);
IMPORT DWORD WINAPI GetACP(void);

extern char __ImageBase;

/* TLS のディレクトリ (IMAGE_TLS_DIRECTORY64)。C の実行時ライブラリが無いので自分で置く。 */
typedef struct {
    void *start;
    void *end;
    DWORD *index;
    const void *callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;
DWORD _tls_index = 5;
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;
__attribute__((used)) const TLS_DIRECTORY _tls_used = {&_tls_start, &_tls_end, &_tls_index, NULL, 0x20, 0};
static __declspec(thread) DWORD counter = 0x1234u;

/* 入口に着いたときの RCX、RDX、RSP、RFLAGS。 */
__attribute__((used)) static QWORD first[4];
__attribute__((used)) static unsigned short control;
__attribute__((used)) static DWORD mxcsr;

static QWORD teb(DWORD at) {
    QWORD value;
    __asm__("movq %%gs:(%1), %0" : "=r"(value) : "r"((QWORD)at));
    return value;
}

static void line_wide(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(" ");
    put_hex((DWORD)value);
    put("\r\n");
}

static DWORD zero(const void *bytes, DWORD len) {
    const unsigned char *at = bytes;
    DWORD i;
    for (i = 0; i < len; i++) {
        if (at[i] != 0) {
            return 0;
        }
    }
    return 1;
}

__attribute__((used, noreturn)) static void begin(void) {
    const unsigned char *peb = (const unsigned char *)teb(0x60);
    const unsigned char *parameters = *(const unsigned char *const *)(peb + 0x20);
    QWORD marker = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    line("entry.rcx", first[0] == (QWORD)peb);
    line("entry.rdx", first[1] == (QWORD)&entry);
    line("entry.rsp", (DWORD)first[2] & 0xFu);
    line("entry.flags", (DWORD)first[3]);
    line("entry.control", control);
    line("entry.mxcsr", mxcsr);
    line("teb.self", *(const QWORD *)(teb(0x30) + 0x30) == teb(0x30));
    line("teb.stack", teb(0x08) > (QWORD)&marker && teb(0x10) < (QWORD)&marker);
    line("teb.top", (DWORD)(teb(0x08) - first[2]) < 0x1000u);
    line("teb.process", teb(0x40) == GetCurrentProcessId());
    line("teb.thread", teb(0x48) == GetCurrentThreadId());
    line("teb.fiber", (DWORD)teb(0x20));
    line("peb.image", *(const void *const *)(peb + 0x10) == &__ImageBase);
    line("params.flags", *(const DWORD *)(parameters + 0x08) & 1u);
    line("params.output", *(const HANDLE *)(parameters + 0x28) == out);

    counter++;
    line("tls.value", counter);
    line("tls.index", _tls_index);

    line("module.a", GetModuleHandleA(NULL) == (HANDLE)&__ImageBase);
    line("module.w", GetModuleHandleW(NULL) == (HANDLE)&__ImageBase);
    SetLastError(0);
    line_wide("module.none", (QWORD)GetModuleHandleA("no-such-module.dll"));
    line("module.error", GetLastError());

    /* 最後のエラーは、スレッド環境の欄そのもの。 */
    SetLastError(0x12345678u);
    line("error.set", (DWORD)teb(0x68));
    __asm__("movl %0, %%gs:0x68" : : "r"(0x87654321u));
    line("error.get", GetLastError());

    /* 引数の上の半分のごみは見ない。答えの符号。 */
    line("muldiv", (DWORD)MulDiv(-7, 3, 2));
    line("acp", GetACP());
    line("length", (DWORD)lstrlenA("sixty-four"));
    line_wide("length.null", (QWORD)(LONGLONG)lstrlenA(NULL));

    {
        const char *narrow = GetCommandLineA();
        const unsigned short *wide = GetCommandLineW();
        DWORD at = 0;
        while (narrow[at] != 0 && (unsigned char)narrow[at] == wide[at]) {
            at++;
        }
        line("command", at > 0 && narrow[at] == 0 && wide[at] == 0);
    }
    {
        unsigned short wide[8] = {0};
        char narrow[8] = {0};
        BOOL used = 7;
        line("widen", (DWORD)MultiByteToWideChar(932, 0, "a\x82\xa0", -1, wide, 8));
        line("widen.kana", wide[1]);
        wide[0] = 0x0e01;
        line("narrow", (DWORD)WideCharToMultiByte(932, 0, wide, 2, narrow, 8, "#", &used));
        line("narrow.bytes", (unsigned char)narrow[0] << 16 | (unsigned char)narrow[1] << 8 | (unsigned char)narrow[2]);
        line("narrow.used", (DWORD)used);
    }
    {
        /* 幅で形の変わる構造体。隣の欄とすき間を壊さない。 */
        struct {
            STARTUPINFO info;
            QWORD after;
        } a, w;
        DWORD i;
        for (i = 0; i < sizeof(a); i++) {
            ((unsigned char *)&a)[i] = 0xCC;
            ((unsigned char *)&w)[i] = 0xCC;
        }
        GetStartupInfoA(&a.info);
        GetStartupInfoW(&w.info);
        line("startup.cb", a.info.cb << 16 | w.info.cb);
        line("startup.flags", a.info.flags << 16 | w.info.flags);
        line("startup.output", a.info.output == out && w.info.output == out);
        line("startup.reserved", a.info.reserved_bytes == 0 && a.info.reserved_data == NULL);
        line("startup.title", a.info.title != NULL && lstrlenA(a.info.title) > 0);
        line_wide("startup.after", a.after & w.after);
    }
    {
        /* 8 バイトのハンドルの並び。 */
        HANDLE events[2];
        events[0] = CreateEventA(NULL, FALSE, FALSE, NULL);
        events[1] = CreateEventW(NULL, FALSE, FALSE, NULL);
        line("events", events[0] != NULL && events[1] != NULL && events[0] != events[1]);
        line("wait.none", WaitForMultipleObjects(2, events, FALSE, 0));
        line("event.set", (DWORD)SetEvent(events[1]));
        line("wait.second", WaitForMultipleObjects(2, events, FALSE, INFINITE));
        line("wait.again", WaitForSingleObject(events[1], 1));
        line("event.close", (DWORD)(CloseHandle(events[0]) && CloseHandle(events[1])));
    }
    {
        /* 4 GiB を超える位置 (64 ビットの引数)。失敗のハンドルは 64 ビットの -1。 */
        HANDLE file = CreateFileA("x64call.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
        LONGLONG position = -1;
        DWORD done = 0;
        char bytes[4] = {0};
        line("file", file != INVALID_HANDLE_VALUE);
        line("file.type", GetFileType(file));
        line("file.write", (DWORD)WriteFile(file, "wide", 4, &done, NULL) << 16 | done);
        line("seek.far", (DWORD)SetFilePointerEx(file, 0x123456789LL, &position, 0));
        line_wide("seek.position", (QWORD)position);
        line("seek.back", (DWORD)SetFilePointerEx(file, -0x123456787LL, &position, 1));
        line_wide("seek.position2", (QWORD)position);
        line("file.read", (DWORD)ReadFile(file, bytes, 4, &done, NULL) << 16 | done);
        line("file.bytes", (unsigned char)bytes[0] << 8 | (unsigned char)bytes[1]);
        line("file.close", (DWORD)CloseHandle(file));
        line("file.delete", (DWORD)DeleteFileA("x64call.tmp"));
        line_wide("file.missing", (QWORD)CreateFileA("x64call.tmp", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL));
        line("file.error", GetLastError());
    }
    {
        unsigned char *memory = VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        DWORD old = 0;
        line("memory", memory != NULL && zero(memory, 0x2000));
        memory[0x1fff] = 1;
        line("memory.protect", (DWORD)VirtualProtect(memory, 0x1000, 0x02u, &old));
        line("memory.old", old);
        line("memory.free", (DWORD)VirtualFree(memory, 0, MEM_RELEASE));
        line("memory.again", (DWORD)VirtualFree(memory, 0, MEM_RELEASE));
        line("memory.error", GetLastError());
    }
    {
        QWORD before = GetTickCount64();
        LONGLONG count = 0;
        LONGLONG later = 0;
        line("counter", (DWORD)QueryPerformanceCounter(&count));
        Sleep(20);
        QueryPerformanceCounter(&later);
        line("counter.later", later > count);
        line("tick.later", GetTickCount64() > before);
    }
    {
        DWORD session = 0x5a5a5a5au;
        line("session.found", (DWORD)ProcessIdToSessionId(GetCurrentProcessId(), &session));
        line("session.active", session == WTSGetActiveConsoleSessionId());
    }
    {
        DWORD persists[3] = {9, 9, 9};
        line("cred.isa", (DWORD)CredIsMarshaledCredentialA("@@CCAAAAA0BA"));
        line("cred.isw", (DWORD)CredIsMarshaledCredentialW(L"@@CCAAAAA0BA"));
        line("cred.types", (DWORD)CredGetSessionTypes(3, persists));
        line("cred.types.last", persists[2]);
        CredFree(0);
    }
    ExitProcess(42);
}

__attribute__((naked)) void entry(void) {
    __asm__("movq %rcx, first(%rip)\n\t"
            "movq %rdx, first+8(%rip)\n\t"
            "movq %rsp, first+16(%rip)\n\t"
            "pushfq\n\t"
            "popq first+24(%rip)\n\t"
            "fnstcw control(%rip)\n\t"
            "stmxcsr mxcsr(%rip)\n\t"
            "jmp begin");
}
