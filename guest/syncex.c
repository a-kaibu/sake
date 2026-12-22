/*
 * 合図の W 版と Ex 版で作る・開くことと、ハンドルの権利の縦断シナリオ (kernel32 の CreateEventW・CreateEventExW・OpenEventW・
 * CreateSemaphoreW・CreateSemaphoreExW・OpenSemaphoreW・CreateMutexExW・CreateWaitableTimerW・CreateWaitableTimerExW・
 * OpenWaitableTimerA・OpenWaitableTimerW・PulseEvent)。
 *
 * - create: 種類ごとに、権利と旗を変えて Ex 版で作った答え。作れたハンドルで、種類ごとの操作と待ちができるか。
 * - open: 権利を変えて名前で開いた答えと、同じ操作。
 * - names: 種類の違う同じ名前・綴りの違い・前置き・空の名前・長い名前。
 * - state: 同じ名前で作り直したときに初めの状態と上限が残るか。
 *
 * 操作の並びは、待ち (0 ミリ秒)、SetEvent、ResetEvent、PulseEvent、ReleaseSemaphore、ReleaseMutex、SetWaitableTimer、
 * CancelWaitableTimer の、答えと最後のエラー (- はエラーが前のまま)。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI CreateEventW(LPVOID security, BOOL manual, BOOL initial, const WCHAR *name);
IMPORT HANDLE WINAPI CreateEventExA(LPVOID security, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateEventExW(LPVOID security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenEventW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateSemaphoreW(LPVOID security, LONG initial, LONG maximum, const WCHAR *name);
IMPORT HANDLE WINAPI CreateSemaphoreExW(LPVOID security, LONG initial, LONG maximum, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenSemaphoreW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateMutexExA(LPVOID security, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateMutexExW(LPVOID security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenMutexW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateWaitableTimerW(LPVOID security, BOOL manual, const WCHAR *name);
IMPORT HANDLE WINAPI CreateWaitableTimerExA(LPVOID security, LPCSTR name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateWaitableTimerExW(LPVOID security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenWaitableTimerA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI OpenWaitableTimerW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT BOOL WINAPI PulseEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *previous);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, LPVOID routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static const DWORD ACCESS[] = {0, 1, 2, 3, 4, 0x20000, 0x40000, 0x100000, 0x100001, 0x100002, 0x100003, 0x1F0000, 0x1F0001, 0x1F0003, 0x1F0007, 0x1F0008, 0x1F0200, 0x1F8000, 0x200000, 0x1000000, 0x2000000, 0x10000000, 0x20000000, 0x40000000, 0x80000000u};
static const char *const KINDS[] = {"event", "semaphore", "mutex", "timer"};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[400];
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

static HANDLE create(DWORD kind, const char *name, DWORD flags, DWORD access) {
    const WCHAR *wide = name == NULL ? NULL : widened(name);
    SetLastError(MARK);
    switch (kind) {
    case 0:
        return CreateEventExW(NULL, wide, flags, access);
    case 1:
        return CreateSemaphoreExW(NULL, 1, 3, wide, flags, access);
    case 2:
        return CreateMutexExW(NULL, wide, flags, access);
    default:
        return CreateWaitableTimerExW(NULL, wide, flags, access);
    }
}

static HANDLE open(DWORD kind, const char *name, BOOL inherit, DWORD access) {
    const WCHAR *wide = name == NULL ? NULL : widened(name);
    SetLastError(MARK);
    switch (kind) {
    case 0:
        return OpenEventW(access, inherit, wide);
    case 1:
        return OpenSemaphoreW(access, inherit, wide);
    case 2:
        return OpenMutexW(access, inherit, wide);
    default:
        return OpenWaitableTimerW(access, inherit, wide);
    }
}

static void small(DWORD value) {
    char digits[12];
    DWORD at = sizeof digits;
    digits[--at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(digits + at);
}

static void did(DWORD result) {
    DWORD error = GetLastError();
    put(" ");
    if (result == 0xFFFFFFFFu) {
        put("F");
    } else {
        small(result);
    }
    put(":");
    if (error == MARK) {
        put("-");
    } else {
        small(error);
    }
}

static void operate(HANDLE handle) {
    LONGLONG due = 0;
    SetLastError(MARK);
    did(WaitForSingleObject(handle, 0));
    SetLastError(MARK);
    did((DWORD)SetEvent(handle));
    SetLastError(MARK);
    did((DWORD)ResetEvent(handle));
    SetLastError(MARK);
    did((DWORD)PulseEvent(handle));
    SetLastError(MARK);
    did((DWORD)ReleaseSemaphore(handle, 1, NULL));
    SetLastError(MARK);
    did((DWORD)ReleaseMutex(handle));
    due = -10000000000LL;
    SetLastError(MARK);
    did((DWORD)SetWaitableTimer(handle, &due, 0, NULL, NULL, FALSE));
    SetLastError(MARK);
    did((DWORD)CancelWaitableTimer(handle));
}

static void shown(HANDLE handle) {
    put_value(" made", handle != NULL);
    put_value(" error", GetLastError());
    if (handle != NULL) {
        operate(handle);
        CloseHandle(handle);
    }
    put("\r\n");
}

static void creates(DWORD kind) {
    static const DWORD FLAGS[] = {0, 1, 2, 3, 4, 8, 0x10, 0x80000000u};
    DWORD i;
    for (i = 0; i < COUNT(FLAGS); i++) {
        put(KINDS[kind]);
        put_value(" flags", FLAGS[i]);
        shown(create(kind, NULL, FLAGS[i], 0x1F0003));
    }
    for (i = 0; i < COUNT(ACCESS); i++) {
        put(KINDS[kind]);
        put_value(" create", ACCESS[i]);
        shown(create(kind, NULL, 0, ACCESS[i]));
    }
}

static void opens(DWORD kind) {
    HANDLE first = create(kind, "SakeSyncEx", 1, 0x1F0003);
    DWORD i;
    for (i = 0; i < COUNT(ACCESS); i++) {
        put(KINDS[kind]);
        put_value(" open", ACCESS[i]);
        shown(open(kind, "SakeSyncEx", (BOOL)(i & 1), ACCESS[i]));
        put(KINDS[kind]);
        put_value(" again", ACCESS[i]);
        shown(create(kind, "SakeSyncEx", 0, ACCESS[i]));
    }
    CloseHandle(first);
}

/* 初めの種類で作った名前を、他の種類で作り、開く。 */
static void kinds(void) {
    DWORD one;
    DWORD two;
    for (one = 0; one < 4; one++) {
        HANDLE first = create(one, "SakeSyncKind", 0, 0x1F0003);
        for (two = 0; two < 4; two++) {
            HANDLE made = create(two, "SakeSyncKind", 0, 0x1F0003);
            put("kinds ");
            put(KINDS[one]);
            put(" ");
            put(KINDS[two]);
            put_value(" create", made != NULL);
            put_value(" error", GetLastError());
            CloseHandle(made);
            made = open(two, "SakeSyncKind", FALSE, 0x100000);
            put_value(" open", made != NULL);
            put_value(" error", GetLastError());
            CloseHandle(made);
            put("\r\n");
        }
        CloseHandle(first);
    }
}

static void names(DWORD kind) {
    static const char *const SPELLINGS[] = {"SakeSyncName", "sakesyncname", "Local\\SakeSyncName", "local\\SakeSyncName", "Global\\SakeSyncName", "Session\\1\\SakeSyncName", "Sake\\SyncName", "\\SakeSyncName", "SakeSyncName ", "", "Local\\", "Global\\", "a\\", "\xE9", NULL};
    static char longer[400];
    HANDLE first = create(kind, "SakeSyncName", 0, 0x1F0003);
    DWORD i;
    for (i = 0; i < COUNT(SPELLINGS); i++) {
        HANDLE made = open(kind, SPELLINGS[i], FALSE, 0x100000);
        put(KINDS[kind]);
        put(" name [");
        put(SPELLINGS[i] == NULL ? "(null)" : i == 13 ? "e9" : SPELLINGS[i]);
        put("]");
        put_value(" open", made != NULL);
        put_value(" error", GetLastError());
        CloseHandle(made);
        made = create(kind, SPELLINGS[i], 0, 0x1F0003);
        put_value(" create", made != NULL);
        put_value(" error", GetLastError());
        CloseHandle(made);
        put("\r\n");
    }
    CloseHandle(first);
    for (i = 256; i < 264; i++) {
        HANDLE made;
        DWORD k;
        for (k = 0; k < i; k++) {
            longer[k] = 'n';
        }
        longer[i] = 0;
        made = create(kind, longer, 0, 0x1F0003);
        put(KINDS[kind]);
        put_value(" long", i);
        put_value(" create", made != NULL);
        put_value(" error", GetLastError());
        CloseHandle(made);
        made = open(kind, longer, FALSE, 0x100000);
        put_value(" open", made != NULL);
        put_value(" error", GetLastError());
        CloseHandle(made);
        put("\r\n");
    }
}

/* 同じ名前で作り直したときの状態: 初めの指定が残る。 */
static void states(void) {
    HANDLE one;
    HANDLE two;
    LONG previous = -1;
    SetLastError(MARK);
    one = CreateEventW(NULL, TRUE, TRUE, widened("SakeSyncState"));
    put("state event");
    did(one != NULL);
    SetLastError(MARK);
    two = CreateEventW(NULL, FALSE, FALSE, widened("SakeSyncState"));
    did(two != NULL);
    did(WaitForSingleObject(two, 0));
    did(WaitForSingleObject(one, 0));
    SetLastError(MARK);
    did((DWORD)PulseEvent(two));
    did(WaitForSingleObject(one, 0));
    CloseHandle(one);
    CloseHandle(two);
    put("\r\nstate semaphore");
    SetLastError(MARK);
    one = CreateSemaphoreW(NULL, 1, 2, widened("SakeSyncState"));
    did(one != NULL);
    SetLastError(MARK);
    two = CreateSemaphoreW(NULL, 5, 9, widened("SakeSyncState"));
    did(two != NULL);
    SetLastError(MARK);
    did((DWORD)ReleaseSemaphore(two, 1, &previous));
    did((DWORD)previous);
    SetLastError(MARK);
    did((DWORD)ReleaseSemaphore(two, 1, &previous));
    CloseHandle(one);
    CloseHandle(two);
    put("\r\nstate semaphore refused");
    SetLastError(MARK);
    did(CreateSemaphoreW(NULL, 1, 0, NULL) != NULL);
    SetLastError(MARK);
    did(CreateSemaphoreW(NULL, 3, 2, NULL) != NULL);
    SetLastError(MARK);
    did(CreateSemaphoreW(NULL, -1, 2, NULL) != NULL);
    SetLastError(MARK);
    did(CreateSemaphoreExW(NULL, 1, -1, NULL, 0, 0x1F0003) != NULL);
    SetLastError(MARK);
    did(CreateSemaphoreExW(NULL, 3, 2, NULL, 1, 0x1F0003) != NULL);
    put("\r\nstate timer");
    SetLastError(MARK);
    one = CreateWaitableTimerW(NULL, TRUE, widened("SakeSyncState"));
    did(one != NULL);
    SetLastError(MARK);
    two = CreateWaitableTimerW(NULL, FALSE, widened("SakeSyncState"));
    did(two != NULL);
    CloseHandle(one);
    SetLastError(MARK);
    one = OpenWaitableTimerA(0x1F0003, FALSE, "SakeSyncState");
    did(one != NULL);
    CloseHandle(one);
    CloseHandle(two);
    SetLastError(MARK);
    did(OpenWaitableTimerA(0x1F0003, FALSE, "SakeSyncState") != NULL);
    put("\r\nstate ansi");
    SetLastError(MARK);
    one = CreateEventExA(NULL, "SakeSyncAnsi", 3, 0x100000);
    did(one != NULL);
    did(WaitForSingleObject(one, 0));
    CloseHandle(one);
    SetLastError(MARK);
    one = CreateMutexExA(NULL, "SakeSyncAnsi", 1, 0x100000);
    did(one != NULL);
    CloseHandle(one);
    SetLastError(MARK);
    one = CreateWaitableTimerExA(NULL, "SakeSyncAnsi", 1, 0x1F0003);
    did(one != NULL);
    CloseHandle(one);
    put("\r\n");
}

void entry(void) {
    DWORD kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("syncex: start\r\n");
    for (kind = 0; kind < 4; kind++) {
        creates(kind);
        opens(kind);
        names(kind);
    }
    kinds();
    states();
    put("syncex: end\r\n");
    ExitProcess(42);
}
