/*
 * kernel32 の名前付きパイプの両端のプロセスの番号、Toolhelp32ReadProcessMemory、SetThreadLocale。番号は現在のプロセスの番号と
 * 同じかで書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define PIPE_ACCESS_DUPLEX 3u
#define GENERIC_READ_WRITE 0xC0000000u
#define OPEN_EXISTING 3u
#define CP_THREAD_ACP 3u

typedef unsigned short WCHAR;
typedef unsigned char BYTE;

IMPORT HANDLE WINAPI CreateNamedPipeA(LPCSTR name, DWORD open, DWORD mode, DWORD instances, DWORD out_size, DWORD in_size, DWORD timeout, LPVOID security);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, LPVOID security, DWORD size);
IMPORT BOOL WINAPI GetNamedPipeServerProcessId(HANDLE pipe, DWORD *id);
IMPORT BOOL WINAPI GetNamedPipeClientProcessId(HANDLE pipe, DWORD *id);
IMPORT BOOL WINAPI DisconnectNamedPipe(HANDLE pipe);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT BOOL WINAPI Toolhelp32ReadProcessMemory(DWORD process, const void *base, void *buffer, DWORD size, DWORD *read);
IMPORT DWORD WINAPI GetThreadLocale(void);
IMPORT BOOL WINAPI SetThreadLocale(DWORD locale);
IMPORT DWORD WINAPI GetACP(void);
IMPORT int WINAPI MultiByteToWideChar(DWORD page, DWORD flags, LPCSTR text, int length, WCHAR *wide, int room);
IMPORT BOOL WINAPI IsDBCSLeadByteEx(DWORD page, BYTE byte);

static const char source[] = "0123456789";

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void field(const char *label, DWORD value) {
    put(label);
    put_hex(value);
    put("\r\n");
}

/* 番号の受け取り先は先に 0xAAAAAAAA で埋め、現在のプロセスの番号なら 1、書かれていなければ 2、他は 0 を書く。 */
static void who(const char *label, BOOL(WINAPI *ask)(HANDLE, DWORD *), HANDLE pipe) {
    DWORD id = 0xAAAAAAAAu;
    SetLastError(MARK);
    answer(label, (DWORD)ask(pipe, &id));
    field("  own=", id == GetCurrentProcessId() ? 1u : id == 0xAAAAAAAAu ? 2u : 0u);
}

static void both(const char *label, HANDLE pipe) {
    put(label);
    put("\r\n");
    who("  server", GetNamedPipeServerProcessId, pipe);
    who("  client", GetNamedPipeClientProcessId, pipe);
}

static void pipes(void) {
    HANDLE server = CreateNamedPipeA("\\\\.\\pipe\\sake-procmisc", PIPE_ACCESS_DUPLEX, 0, 1, 64, 64, 0, 0);
    HANDLE client;
    HANDLE read;
    HANDLE write;

    both("unconnected", server);
    client = CreateFileA("\\\\.\\pipe\\sake-procmisc", GENERIC_READ_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    both("server end", server);
    both("client end", client);
    DisconnectNamedPipe(server);
    both("disconnected server", server);
    both("disconnected client", client);
    CloseHandle(client);
    CloseHandle(server);
    both("closed", server);
    both("null", 0);
    both("standard output", GetStdHandle((DWORD)-11));
    CreatePipe(&read, &write, 0, 0);
    both("anonymous read", read);
    both("anonymous write", write);
    CloseHandle(read);
    CloseHandle(write);
    CreatePipe(&read, &write, 0, 0);
    put("null out\r\n");
    SetLastError(MARK);
    answer("  server", (DWORD)GetNamedPipeServerProcessId(read, 0));
}

static void read_memory(const char *label, DWORD process, const void *base, DWORD size) {
    char buffer[16];
    DWORD read = 0xAAAAAAAAu;
    DWORD i;
    for (i = 0; i < sizeof buffer; i++)
        buffer[i] = '.';
    SetLastError(MARK);
    answer(label, (DWORD)Toolhelp32ReadProcessMemory(process, base, buffer, size, &read));
    field("  read=", read);
    put("  buffer=");
    for (i = 0; i < 12; i++) {
        char one[2];
        one[0] = buffer[i] ? buffer[i] : '0';
        one[1] = 0;
        put(one);
    }
    put("\r\n");
}

static void memory(void) {
    char buffer[4];
    read_memory("current", 0, source, 4);
    read_memory("own", GetCurrentProcessId(), source, 4);
    read_memory("nothing", 0, source, 0);
    read_memory("unreadable", 0, (const void *)16, 4);
    read_memory("unknown process", 0xFFFFFFF0u, source, 4);
    put("null count\r\n");
    SetLastError(MARK);
    answer("  current", (DWORD)Toolhelp32ReadProcessMemory(0, source, buffer, 4, 0));
}

static void seen(const char *label) {
    static const char two[] = "\x82\xa0";
    WCHAR wide[4];
    wide[0] = 0;
    put(label);
    put("\r\n");
    field("  locale=", GetThreadLocale());
    field("  acp=", GetACP());
    field("  units=", (DWORD)MultiByteToWideChar(CP_THREAD_ACP, 0, two, 2, wide, 4));
    field("  first=", wide[0]);
    field("  lead=", (DWORD)IsDBCSLeadByteEx(CP_THREAD_ACP, 0x82));
}

static void set(const char *label, DWORD locale) {
    SetLastError(MARK);
    answer(label, (DWORD)SetThreadLocale(locale));
    seen("  after");
}

static DWORD WINAPI other(LPVOID unused) {
    (void)unused;
    seen("new thread");
    return 0;
}

static void locales(void) {
    HANDLE thread;
    seen("start");
    set("en-US", 0x409);
    thread = CreateThread(0, 0, other, 0, 0, 0);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    set("ja-JP", 0x411);
    set("de-DE", 0x407);
    set("user default", 0x400);
    set("en-US again", 0x409);
    set("system default", 0x800);
    set("zero", 0);
    set("neutral en", 9);
    set("invariant", 0x7F);
    set("unknown", 0xFFFF);
    set("sorted de", 0x10407);
    set("wrong sort", 0x70409);
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle((DWORD)-11);
    put("procmisc: start\r\n");
    pipes();
    memory();
    locales();
    ExitProcess(42);
}
