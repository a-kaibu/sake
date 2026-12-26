/*
 * プロセッサと NUMA の問い合わせ、IsWow64Process2、SetCriticalSectionSpinCount、InterlockedPushListSList(Ex)。
 *
 * プロセッサの番号のように走るたびに変わる値は、範囲の中かだけを書く。
 */
#include "out.h"

#define MARK 1234u

typedef unsigned short USHORT;
typedef unsigned long long ULONGLONG;

typedef struct {
    DWORD debug;
    LONG lock;
    LONG recursion;
    DWORD owner;
    DWORD semaphore;
    DWORD spin;
} CRITICAL_SECTION;

typedef struct {
    DWORD oem;
    DWORD page;
    LPVOID low;
    LPVOID high;
    DWORD mask;
    DWORD processors;
    DWORD type;
    DWORD granularity;
    DWORD level_revision;
} SYSTEM_INFO;

typedef struct {
    USHORT group;
    unsigned char number;
    unsigned char reserved;
} PROCESSOR_NUMBER;

typedef struct {
    DWORD mask;
    USHORT group;
    USHORT reserved[3];
} GROUP_AFFINITY;

typedef struct Entry {
    struct Entry *next;
    DWORD value;
} Entry;

typedef struct {
    Entry *first;
    USHORT depth;
    USHORT count;
} __attribute__((aligned(8))) HEADER;

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT __declspec(noreturn) void WINAPI ExitProcess(DWORD code);
IMPORT void WINAPI GetSystemInfo(SYSTEM_INFO *info);
IMPORT DWORD WINAPI GetCurrentProcessorNumber(void);
IMPORT void WINAPI GetCurrentProcessorNumberEx(PROCESSOR_NUMBER *number);
IMPORT BOOL WINAPI GetNumaHighestNodeNumber(DWORD *node);
IMPORT BOOL WINAPI GetNumaNodeProcessorMask(unsigned char node, ULONGLONG *mask);
IMPORT BOOL WINAPI GetNumaNodeProcessorMaskEx(USHORT node, GROUP_AFFINITY *affinity);
IMPORT void WINAPI FlushProcessWriteBuffers(void);
IMPORT BOOL WINAPI IsWow64Process2(HANDLE process, USHORT *machine, USHORT *native);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT BOOL WINAPI InitializeCriticalSectionAndSpinCount(CRITICAL_SECTION *section, DWORD spin);
IMPORT DWORD WINAPI SetCriticalSectionSpinCount(CRITICAL_SECTION *section, DWORD spin);
/* x86 の InterlockedPushListSList は __fastcall。 */
typedef Entry *(__fastcall *PushList)(HEADER *header, Entry *first, Entry *last, DWORD count);
IMPORT void *WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(void *module, LPCSTR name);
IMPORT void WINAPI InitializeSListHead(HEADER *header);
IMPORT Entry *WINAPI InterlockedPushListSListEx(HEADER *header, Entry *first, Entry *last, DWORD count);
IMPORT Entry *WINAPI InterlockedFlushSList(HEADER *header);

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void say(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    field("returned", value);
    field("error", error);
    put("\r\n");
}

static DWORD processors;

static void numbers(void) {
    SYSTEM_INFO info;
    PROCESSOR_NUMBER number = {0xAAAA, 0xAA, 0xAA};
    DWORD node = 0x5555u;
    DWORD current;
    GetSystemInfo(&info);
    processors = info.processors;
    SetLastError(MARK);
    current = GetCurrentProcessorNumber();
    say("current.below", current < processors);
    GetCurrentProcessorNumberEx(&number);
    put("current.ex");
    field("group", number.group);
    field("below", number.number < processors);
    field("reserved", number.reserved);
    put("\r\n");
    SetLastError(MARK);
    say("highest", GetNumaHighestNodeNumber(&node));
    line("  node", node);
}

static void masks(unsigned char node) {
    ULONGLONG mask = 0x5555555555555555ull;
    GROUP_AFFINITY affinity = {0x55555555u, 0x5555, {0x5555, 0x5555, 0x5555}};
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    line("node", node);
    SetLastError(MARK);
    say("  mask", GetNumaNodeProcessorMask(node, &mask));
    line("    low.is.system", (DWORD)mask == info.mask);
    line("    low", (DWORD)mask == info.mask ? 0 : (DWORD)mask);
    line("    high", (DWORD)(mask >> 32));
    SetLastError(MARK);
    say("  mask.ex", GetNumaNodeProcessorMaskEx(node, &affinity));
    line("    low.is.system", affinity.mask == info.mask);
    line("    low", affinity.mask == info.mask ? 0 : affinity.mask);
    line("    group", affinity.group);
    line("    reserved", (DWORD)affinity.reserved[0] | affinity.reserved[1] | affinity.reserved[2]);
}

static void wow(void) {
    USHORT machine = 0x5555;
    USHORT native = 0x5555;
    SetLastError(MARK);
    say("wow2", IsWow64Process2(GetCurrentProcess(), &machine, &native));
    line("  machine", machine);
    line("  native", native);
    machine = 0x5555;
    SetLastError(MARK);
    say("wow2.no.native", IsWow64Process2(GetCurrentProcess(), &machine, NULL));
    line("  machine", machine);
    machine = 0x5555;
    native = 0x5555;
    SetLastError(MARK);
    say("wow2.null.process", IsWow64Process2(NULL, &machine, &native));
    line("  machine", machine);
    line("  native", native);
}

static void spin(const char *name, CRITICAL_SECTION *section, DWORD value) {
    DWORD before;
    SetLastError(MARK);
    before = SetCriticalSectionSpinCount(section, value);
    say(name, before);
    line("  field", section->spin);
}

static void spins(void) {
    CRITICAL_SECTION section;
    InitializeCriticalSection(&section);
    line("spin.plain", section.spin);
    spin("spin.set.100", &section, 100);
    spin("spin.set.0", &section, 0);
    spin("spin.set.high", &section, 0x12345678u);
    spin("spin.set.all", &section, 0xFFFFFFFFu);
    InitializeCriticalSectionAndSpinCount(&section, 4000);
    line("spin.counted", section.spin);
    spin("spin.set.5", &section, 5);
}

static Entry entries[5];

static void header(const HEADER *head) {
    DWORD which = 0x99u;
    DWORD i;
    for (i = 0; i < 5; i++) {
        if (head->first == &entries[i]) {
            which = i;
        }
    }
    field("first", which);
    field("depth", head->depth);
    field("count", head->count);
    put("\r\n");
}

static void pushed(const char *name, Entry *before) {
    put(name);
    field("before", before ? (DWORD)(before - entries) : 0x99u);
}

static void lists(void) {
    HEADER head;
    Entry *walk;
    DWORD i;
    for (i = 0; i < 5; i++) {
        entries[i].value = i;
    }
    PushList push = (PushList)GetProcAddress(GetModuleHandleA("kernel32.dll"), "InterlockedPushListSList");
    InitializeSListHead(&head);
    entries[0].next = &entries[1];
    entries[1].next = &entries[4];
    SetLastError(MARK);
    pushed("push.two", push(&head, &entries[0], &entries[1], 2));
    header(&head);
    line("  last.next.is.null", entries[1].next == NULL);
    entries[2].next = &entries[3];
    pushed("push.ex", InterlockedPushListSListEx(&head, &entries[2], &entries[3], 2));
    header(&head);
    line("  last.next.is.0", entries[3].next == &entries[0]);
    pushed("push.miscounted", push(&head, &entries[4], &entries[4], 7));
    header(&head);
    say("walk", 0);
    for (walk = InterlockedFlushSList(&head); walk; walk = walk->next) {
        line("  value", walk->value);
    }
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("numaspin: start\r\n");
    numbers();
    masks(0);
    masks(1);
    SetLastError(MARK);
    FlushProcessWriteBuffers();
    say("flush", 0);
    wow();
    spins();
    lists();
    ExitProcess(42);
}
