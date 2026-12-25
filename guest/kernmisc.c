/*
 * 名前で開くイベントと写像の W 版、プロセッサの割り当て、ヒープの検査、ファイルの名前のコードページ、写像の書き出し、DebugBreak、
 * TerminateProcess の縦断シナリオ。答えと最後のエラー (呼ぶ前に 0x1234) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD code;
    DWORD flags;
    void *next;
    void *address;
    DWORD count;
    DWORD words[15];
} Record;
typedef struct {
    Record *record;
    DWORD *context;
} Pointers;

IMPORT HANDLE WINAPI CreateEventW(void *security, BOOL manual, BOOL initial, const WCHAR *name);
IMPORT HANDLE WINAPI OpenEventW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, const WCHAR *name);
IMPORT HANDLE WINAPI OpenFileMappingW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *view);
IMPORT BOOL WINAPI FlushViewOfFile(const void *view, SIZE_T size);
IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(LPVOID address, SIZE_T size, DWORD type);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *mask, DWORD *system);
IMPORT BOOL WINAPI SetProcessAffinityMask(HANDLE process, DWORD mask);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI HeapCreate(DWORD options, SIZE_T initial, SIZE_T maximum);
IMPORT void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *block);
IMPORT BOOL WINAPI HeapValidate(HANDLE heap, DWORD flags, const void *block);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT BOOL WINAPI AreFileApisANSI(void);
IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT void WINAPI SetFileApisToANSI(void);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition,
                                 DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, LONG(WINAPI *handler)(Pointers *));
IMPORT void WINAPI DebugBreak(void);
IMPORT BOOL WINAPI IsDebuggerPresent(void);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);

#define SENTINEL 0x1234u
#define EVENT_ALL 0x1F0003u
#define MAP_WRITE 2u
#define MAP_READ 4u

static void tell(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line(" error", error);
    SetLastError(SENTINEL);
}

static HANDLE opened(const char *name, HANDLE handle) {
    tell(name, handle != NULL);
    return handle;
}

static void names(void) {
    HANDLE event;
    HANDLE section;
    HANDLE again;
    static char *view;
    static char *read;
    static const char event_names[] = "image";
    char *block;
    SetLastError(SENTINEL);
    opened("event.missing", OpenEventW(EVENT_ALL, FALSE, L"sake-missing"));
    event = opened("event.create", CreateEventW(NULL, TRUE, FALSE, L"sake-event"));
    again = opened("event.open", OpenEventW(EVENT_ALL, FALSE, L"sake-event"));
    SetEvent(again);
    SetLastError(SENTINEL);
    tell("event.same", WaitForSingleObject(event, 0));
    CloseHandle(again);
    SetLastError(SENTINEL);
    opened("event.null", OpenEventW(EVENT_ALL, FALSE, NULL));
    opened("event.empty", OpenEventW(EVENT_ALL, FALSE, L""));
    opened("event.case", OpenEventW(EVENT_ALL, FALSE, L"SAKE-event"));
    again = opened("event.local", OpenEventW(EVENT_ALL, FALSE, L"Local\\sake-event"));
    CloseHandle(again);
    SetLastError(SENTINEL);
    opened("section.kind", OpenFileMappingW(MAP_WRITE, FALSE, L"sake-event"));
    opened("section.missing", OpenFileMappingW(MAP_WRITE, FALSE, L"sake-missing"));
    section = opened("section.create", CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, 4, 0, 0x3000, L"sake-section"));
    opened("event.kind", OpenEventW(EVENT_ALL, FALSE, L"sake-section"));
    again = opened("section.open", OpenFileMappingW(MAP_READ, FALSE, L"sake-section"));
    opened("section.null", OpenFileMappingW(MAP_READ, FALSE, NULL));
    opened("section.empty", OpenFileMappingW(MAP_READ, FALSE, L""));
    view = (char *)MapViewOfFile(section, MAP_WRITE, 0, 0, 0);
    read = (char *)MapViewOfFile(again, MAP_READ, 0, 0, 0);
    view[5] = 'v';
    SetLastError(SENTINEL);
    tell("section.shared", (DWORD)read[5]);
    tell("section.refused", MapViewOfFile(again, MAP_WRITE, 0, 0, 0) != NULL);
    tell("flush.all", (DWORD)FlushViewOfFile(view, 0));
    tell("flush.part", (DWORD)FlushViewOfFile(view + 0x1001, 5));
    tell("flush.over", (DWORD)FlushViewOfFile(view, 0x8000));
    tell("flush.read", (DWORD)FlushViewOfFile(read, 0));
    tell("flush.stack", (DWORD)FlushViewOfFile(&view, 0));
    tell("flush.null", (DWORD)FlushViewOfFile(NULL, 0));
    tell("flush.last", (DWORD)FlushViewOfFile(view + 0x2FFF, 1));
    tell("flush.past", (DWORD)FlushViewOfFile(view + 0x2FFF, 2));
    tell("flush.wrap", (DWORD)FlushViewOfFile(view, 0xFFFFFFFFu));
    tell("flush.image", (DWORD)FlushViewOfFile(event_names, 0));
    tell("flush.image.over", (DWORD)FlushViewOfFile(event_names, 0x1000000));
    block = (char *)VirtualAlloc(NULL, 0x20000, 0x2000, 1);
    VirtualAlloc(block, 0x1000, 0x1000, 4);
    SetLastError(SENTINEL);
    tell("flush.private", (DWORD)FlushViewOfFile(block, 0x1000));
    tell("flush.private.reserved", (DWORD)FlushViewOfFile(block + 0x4000, 1));
    tell("flush.private.last", (DWORD)FlushViewOfFile(block, 0x20000));
    VirtualFree(block, 0, 0x8000);
    SetLastError(SENTINEL);
    tell("flush.free", (DWORD)FlushViewOfFile(block, 1));
    tell("flush.kernel", (DWORD)FlushViewOfFile((void *)0x80000000u, 1));
    UnmapViewOfFile(read);
    SetLastError(SENTINEL);
    tell("flush.unmapped", (DWORD)FlushViewOfFile(read, 0));
    UnmapViewOfFile(view);
    CloseHandle(again);
    CloseHandle(section);
    CloseHandle(event);
}

static DWORD WINAPI idle(LPVOID argument) {
    (void)argument;
    return 0;
}

static void processors(void) {
    HANDLE worker;
    HANDLE opened;
    DWORD mask = 0;
    DWORD system = 0;
    DWORD now = 0;
    HANDLE me = GetCurrentProcess();
    GetProcessAffinityMask(me, &mask, &system);
    SetLastError(SENTINEL);
    tell("affinity.one", (DWORD)SetProcessAffinityMask(me, 1));
    GetProcessAffinityMask(me, &now, &system);
    tell("affinity.now", now);
    tell("affinity.thread", SetThreadAffinityMask((HANDLE)-2, 1));
    tell("affinity.thread.outside", SetThreadAffinityMask((HANDLE)-2, 2));
    tell("affinity.thread.more", SetThreadAffinityMask((HANDLE)-2, 3));
    tell("affinity.six", (DWORD)SetProcessAffinityMask(me, 6));
    GetProcessAffinityMask(me, &now, &system);
    tell("affinity.six.now", now);
    tell("affinity.six.system", system);
    tell("affinity.six.thread", SetThreadAffinityMask((HANDLE)-2, 2));
    tell("affinity.wide", (DWORD)SetProcessAffinityMask(me, 7));
    tell("affinity.wide.thread", SetThreadAffinityMask((HANDLE)-2, 4));
    tell("affinity.narrow", (DWORD)SetProcessAffinityMask(me, 1));
    tell("affinity.narrow.thread", SetThreadAffinityMask((HANDLE)-2, 1));
    worker = CreateThread(NULL, 0, idle, NULL, 4, NULL);
    tell("affinity.new.thread", SetThreadAffinityMask(worker, 1));
    tell("affinity.new.outside", SetThreadAffinityMask(worker, 8));
    ResumeThread(worker);
    WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
    opened = OpenProcess(0x400, FALSE, GetCurrentProcessId());
    SetLastError(SENTINEL);
    tell("affinity.query", (DWORD)SetProcessAffinityMask(opened, 1));
    CloseHandle(opened);
    opened = OpenProcess(0x200, FALSE, GetCurrentProcessId());
    SetLastError(SENTINEL);
    tell("affinity.set", (DWORD)SetProcessAffinityMask(opened, 1));
    tell("affinity.set.zero", (DWORD)SetProcessAffinityMask(opened, 0));
    CloseHandle(opened);
    SetLastError(SENTINEL);
    tell("affinity.null.zero", (DWORD)SetProcessAffinityMask(NULL, 0));
    tell("affinity.zero", (DWORD)SetProcessAffinityMask(me, 0));
    tell("affinity.outside", (DWORD)SetProcessAffinityMask(me, 0x80000000u));
    tell("affinity.more", (DWORD)SetProcessAffinityMask(me, 0x80000001u));
    tell("affinity.null", (DWORD)SetProcessAffinityMask(NULL, 1));
    GetProcessAffinityMask(me, &now, &system);
    tell("affinity.kept", now);
    tell("affinity.back", (DWORD)SetProcessAffinityMask(me, mask));
}

static void heaps(void) {
    HANDLE heap = HeapCreate(0, 0, 0);
    char *block = (char *)HeapAlloc(heap, 0, 24);
    char *other = (char *)HeapAlloc(GetProcessHeap(), 0, 24);
    SetLastError(SENTINEL);
    tell("heap.whole", (DWORD)HeapValidate(heap, 0, NULL));
    tell("heap.block", (DWORD)HeapValidate(heap, 0, block));
    tell("heap.serialize", (DWORD)HeapValidate(heap, 1, block));
    tell("heap.inside", (DWORD)HeapValidate(heap, 0, block + 8));
    tell("heap.other", (DWORD)HeapValidate(heap, 0, other));
    HeapFree(heap, 0, block);
    SetLastError(SENTINEL);
    tell("heap.freed", (DWORD)HeapValidate(heap, 0, block));
    tell("heap.process", (DWORD)HeapValidate(GetProcessHeap(), 0, other));
}

static void pages(void) {
    HANDLE file;
    SetLastError(SENTINEL);
    tell("ansi.first", (DWORD)AreFileApisANSI());
    SetFileApisToOEM();
    tell("ansi.oem", (DWORD)AreFileApisANSI());
    file = CreateFileA("misc\x81.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    tell("oem.create", file != INVALID_HANDLE_VALUE);
    CloseHandle(file);
    SetFileApisToANSI();
    tell("ansi.back", (DWORD)AreFileApisANSI());
    tell("oem.wide", (DWORD)DeleteFileW(L"misc\u00fc.tmp"));
    tell("oem.ansi", (DWORD)DeleteFileA("misc\x81.tmp"));
}

static Record seen;
static DWORD at_break;

static LONG WINAPI on_break(Pointers *pointers) {
    seen = *pointers->record;
    /* CONTEXT の Eip (0xB8)。int3 の次から続ける。 */
    at_break = pointers->context[0xB8 / 4] == (DWORD)pointers->record->address;
    pointers->context[0xB8 / 4] += 1;
    return -1;
}

void entry(void) {
    HANDLE event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names();
    processors();
    heaps();
    pages();
    AddVectoredExceptionHandler(1, on_break);
    SetLastError(SENTINEL);
    tell("debugger", (DWORD)IsDebuggerPresent());
    DebugBreak();
    tell("break", seen.code);
    tell("break.flags", seen.flags);
    tell("break.count", seen.count);
    tell("break.word", seen.words[0]);
    tell("break.at", at_break);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    SetLastError(SENTINEL);
    tell("terminate.null", (DWORD)TerminateProcess(NULL, 7));
    tell("terminate.event", (DWORD)TerminateProcess(event, 7));
    tell("terminate.closed", (DWORD)TerminateProcess((HANDLE)0x7770, 7));
    TerminateProcess(GetCurrentProcess(), 42);
    put("TerminateProcess returned\r\n");
    ExitProcess(1);
}
