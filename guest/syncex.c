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
 * - ansi: A 版の長い名前。
 * - order: 数・旗・名前の誤りの重なる呼び出しの順。
 * - other: 待機可能タイマの関数に、他の種類のハンドルを渡す。
 * - inherit: 属性と開く関数の継承の印。
 * - mapping: 同じ綴りの名前の写像。
 * - pulse: 手動か、初めの状態、待つスレッドの無い PulseEvent とその後の待ち、三つのスレッドが待つ PulseEvent と起きた数。
 * - copy: 写したハンドルの権利と、元を閉じた後のタイマ。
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

IMPORT BOOL WINAPI GetHandleInformation(HANDLE handle, DWORD *flags);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT HANDLE WINAPI OpenFileMappingA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI OpenThread(DWORD access, BOOL inherit, DWORD id);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE source, HANDLE to, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, LPVOID security, DWORD size);
IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE change);
IMPORT HANDLE WINAPI CreateIoCompletionPort(HANDLE file, HANDLE port, DWORD key, DWORD threads);
IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI QueryPerformanceCounter(LONGLONG *count);
IMPORT BOOL WINAPI QueryPerformanceFrequency(LONGLONG *count);
IMPORT void WINAPI Sleep(DWORD milliseconds);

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

static void opens(DWORD kind, const char *prefix, DWORD flags) {
    HANDLE first = create(kind, "SakeSyncEx", flags, 0x1F0003);
    DWORD i;
    for (i = 0; i < COUNT(ACCESS); i++) {
        put(prefix);
        put(KINDS[kind]);
        put_value(" open", ACCESS[i]);
        shown(open(kind, "SakeSyncEx", (BOOL)(i & 1), ACCESS[i]));
        put(prefix);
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
    static const char *const SPELLINGS[] = {"SakeSyncName", "sakesyncname", "Local\\SakeSyncName", "local\\SakeSyncName", "Global\\SakeSyncName", "Session\\1\\SakeSyncName", "Sake\\SyncName", "\\SakeSyncName", "SakeSyncName ", "", "Local\\", "Global\\", "a\\", "\xE9", "Local\\Local\\X", "Local\\Global\\X", "Global\\Local\\X", "Global\\a\\X", "Local\\\\X", NULL};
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
    put("state event=");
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
    put("\r\nstate semaphore=");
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
    put("\r\nstate semaphore refused=");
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
    put("\r\nstate timer=");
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
    put("\r\nstate ansi=");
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

/* A 版の長い名前。 */
static void ansi(void) {
    static char longer[400];
    DWORD i;
    DWORD k;
    for (i = 257; i < 300; i += i < 264 ? 1 : 12) {
        HANDLE made;
        for (k = 0; k < i; k++) {
            longer[k] = 'n';
        }
        longer[i] = 0;
        put_value("ansi long", i);
        SetLastError(MARK);
        made = CreateEventA(NULL, FALSE, FALSE, longer);
        did(made != NULL);
        CloseHandle(made);
        SetLastError(MARK);
        did(OpenEventA(0x1F0003, FALSE, longer) != NULL);
        SetLastError(MARK);
        did(CreateFileMappingA((HANDLE)0xFFFFFFFFu, NULL, 4, 0, 4096, longer) != NULL);
        put("\r\n");
    }
}

/* 誤りの重なる呼び出し。 */
static void orders(void) {
    const WCHAR *bad = widened("a\\b");
    put("order semaphore=");
    SetLastError(MARK);
    did(CreateSemaphoreW(NULL, 3, 2, bad) != NULL);
    SetLastError(MARK);
    did(CreateSemaphoreExW(NULL, 3, 2, bad, 1, 0x1F0003) != NULL);
    put("\r\norder flags=");
    SetLastError(MARK);
    did(CreateEventExW(NULL, bad, 4, 0x1F0003) != NULL);
    SetLastError(MARK);
    did(CreateMutexExW(NULL, bad, 4, 0x1F0001) != NULL);
    SetLastError(MARK);
    did(CreateWaitableTimerExW(NULL, bad, 8, 0x1F0003) != NULL);
    put("\r\norder existing=");
    {
        HANDLE first = CreateSemaphoreW(NULL, 1, 2, widened("SakeSyncOrder"));
        SetLastError(MARK);
        did(CreateSemaphoreW(NULL, 3, 2, widened("SakeSyncOrder")) != NULL);
        SetLastError(MARK);
        did(CreateEventExW(NULL, widened("SakeSyncOrder"), 4, 0x1F0003) != NULL);
        SetLastError(MARK);
        did(CreateEventExW(NULL, widened("SakeSyncOrder"), 0, 0x1000000) != NULL);
        SetLastError(MARK);
        did(OpenEventW(0, FALSE, widened("SakeSyncOrder")) != NULL);
        put("\r\norder audit=");
        SetLastError(MARK);
        did(OpenEventW(0x1000000, FALSE, widened("SakeSyncOrder")) != NULL);
        SetLastError(MARK);
        did(OpenEventW(0x1000000, FALSE, widened("SakeSyncMissing")) != NULL);
        SetLastError(MARK);
        did(CreateEventExW(NULL, widened("a\\b"), 0, 0x1000000) != NULL);
        SetLastError(MARK);
        did(CreateEventExW(NULL, widened("Local\\"), 0, 0x1000000) != NULL);
        SetLastError(MARK);
        did(CreateSemaphoreExW(NULL, 3, 2, widened("SakeSyncOrder"), 0, 0x1000000) != NULL);
        CloseHandle(first);
    }
    put("\r\n");
}

/* 重ねた印の名前が指すもの: 作った名前と、同じものを開く名前。 */
static void nested(void) {
    static const char *const PAIRS[][2] = {
        {"Local\\Local\\SakeSyncNest", "SakeSyncNest"}, {"Local\\Global\\SakeSyncNest", "Global\\SakeSyncNest"},
        {"Global\\Local\\SakeSyncNest", "Global\\SakeSyncNest"}, {"Global\\Global\\SakeSyncNest", "Global\\SakeSyncNest"},
        {"SakeSyncNest", "Local\\Local\\Local\\SakeSyncNest"}};
    static const char *const ENDS[] = {"Local\\Local\\", "Local\\Global\\", "Local\\Local\\\\X", "Local\\Local\\a\\X", "Local\\a\\\\X", "a\\\\X", "Local\\local\\X"};
    DWORD i;
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        HANDLE made;
        HANDLE opened;
        put("nested [");
        put(PAIRS[i][0]);
        put("]");
        SetLastError(MARK);
        made = CreateEventA(NULL, TRUE, TRUE, PAIRS[i][0]);
        did(made != NULL);
        SetLastError(MARK);
        opened = OpenEventA(0x1F0003, FALSE, PAIRS[i][1]);
        did(opened != NULL);
        CloseHandle(opened);
        CloseHandle(made);
        put("\r\n");
    }
    for (i = 0; i < sizeof ENDS / sizeof ENDS[0]; i++) {
        put("nested [");
        put(ENDS[i]);
        put("]");
        SetLastError(MARK);
        did(CreateEventA(NULL, TRUE, TRUE, ENDS[i]) != NULL);
        put("\r\n");
    }
}

static void timed(const char *name, HANDLE handle) {
    LONGLONG due = -10000000000LL;
    put("other ");
    put(name);
    SetLastError(MARK);
    did((DWORD)SetWaitableTimer(handle, &due, 0, NULL, NULL, FALSE));
    SetLastError(MARK);
    did((DWORD)CancelWaitableTimer(handle));
    put("\r\n");
}

/* タイマの関数は、種類より先に権利を見る。 */
static void others(void) {
    HANDLE handle;
    timed("null", NULL);
    timed("unknown", (HANDLE)0x7F0u);
    handle = OpenThread(0x100000, FALSE, GetCurrentThreadId());
    timed("thread synchronize", handle);
    CloseHandle(handle);
    handle = OpenThread(0x100002, FALSE, GetCurrentThreadId());
    timed("thread suspend", handle);
    CloseHandle(handle);
    handle = OpenProcess(0x100000, FALSE, GetCurrentProcessId());
    timed("process synchronize", handle);
    CloseHandle(handle);
    handle = OpenProcess(0x100002, FALSE, GetCurrentProcessId());
    timed("process create thread", handle);
    CloseHandle(handle);
    handle = CreateFileA("syncex.tmp", 0x40000000, 0, NULL, 2, 0, NULL);
    timed("file write", handle);
    CloseHandle(handle);
    handle = CreateFileA("syncex.tmp", 0x80000000u, 3, NULL, 3, 0, NULL);
    timed("file read", handle);
    CloseHandle(handle);
    DeleteFileA("syncex.tmp");
    handle = CreateFileMappingA((HANDLE)0xFFFFFFFFu, NULL, 4, 0, 4096, NULL);
    timed("mapping", handle);
    CloseHandle(handle);
    {
        HANDLE reader = NULL;
        HANDLE writer = NULL;
        CreatePipe(&reader, &writer, NULL, 0);
        timed("pipe read", reader);
        timed("pipe write", writer);
        CloseHandle(reader);
        CloseHandle(writer);
    }
    handle = FindFirstChangeNotificationA(".", FALSE, 1);
    timed("change", handle);
    FindCloseChangeNotification(handle);
    handle = CreateIoCompletionPort(INVALID_HANDLE_VALUE, NULL, 0, 0);
    timed("port", handle);
    CloseHandle(handle);
    handle = CreateToolhelp32Snapshot(2, 0);
    timed("snapshot", handle);
    CloseHandle(handle);
    OpenProcessToken(GetCurrentProcess(), 8, &handle);
    timed("token query", handle);
    CloseHandle(handle);
    OpenProcessToken(GetCurrentProcess(), 0xA, &handle);
    timed("token duplicate", handle);
    CloseHandle(handle);
}

typedef struct {
    DWORD length;
    LPVOID descriptor;
    BOOL inherit;
} ATTRIBUTES;

static void flags_of(HANDLE handle) {
    DWORD flags = 0xFFFF;
    DWORD error = GetLastError();
    put(" made=");
    small(handle != NULL);
    put(" error=");
    small(error);
    GetHandleInformation(handle, &flags);
    put(" flags=");
    small(flags);
    put("\r\n");
    CloseHandle(handle);
}

static void inherits(void) {
    ATTRIBUTES none = {sizeof none, NULL, FALSE};
    ATTRIBUTES given = {sizeof given, NULL, TRUE};
    HANDLE first = CreateMutexExW(NULL, widened("SakeSyncInherit"), 0, 0x1F0001);
    put("inherit none");
    flags_of(CreateEventExW(&none, NULL, 0, 0x1F0003));
    put("inherit event");
    flags_of(CreateEventExW(&given, NULL, 0, 0x1F0003));
    put("inherit semaphore");
    flags_of(CreateSemaphoreW(&given, 1, 1, NULL));
    put("inherit timer");
    flags_of(CreateWaitableTimerW(&given, FALSE, NULL));
    put("inherit mutex again");
    flags_of(CreateMutexExW(&given, widened("SakeSyncInherit"), 0, 0x1F0001));
    put("inherit open 0");
    flags_of(OpenMutexW(0x1F0001, FALSE, widened("SakeSyncInherit")));
    put("inherit open 1");
    flags_of(OpenMutexW(0x1F0001, TRUE, widened("SakeSyncInherit")));
    put("inherit open 2");
    flags_of(OpenMutexW(0x1F0001, 2, widened("SakeSyncInherit")));
    CloseHandle(first);
}

/* 写像も同じ名前空間と綴りの規則を使うか。 */
static void mappings(void) {
    static const char *const SPELLINGS[] = {"Local\\SakeSyncMap", "local\\SakeSyncMap", "a\\b", "\\SakeSyncMap", "Local\\", ""};
    HANDLE first = CreateWaitableTimerW(NULL, FALSE, widened("SakeSyncMapTimer"));
    DWORD i;
    for (i = 0; i < COUNT(SPELLINGS); i++) {
        HANDLE made;
        put("mapping [");
        put(SPELLINGS[i]);
        put("]");
        SetLastError(MARK);
        made = CreateFileMappingA((HANDLE)0xFFFFFFFFu, NULL, 4, 0, 4096, SPELLINGS[i]);
        did(made != NULL);
        SetLastError(MARK);
        did(OpenFileMappingA(4, FALSE, SPELLINGS[i]) != NULL);
        CloseHandle(made);
        put("\r\n");
    }
    put("mapping timer=");
    SetLastError(MARK);
    did(CreateFileMappingA((HANDLE)0xFFFFFFFFu, NULL, 4, 0, 4096, "SakeSyncMapTimer") != NULL);
    SetLastError(MARK);
    did(OpenFileMappingA(4, FALSE, "SakeSyncMapTimer") != NULL);
    put("\r\n");
    CloseHandle(first);
}

static void copies(void) {
    HANDLE me = (HANDLE)0xFFFFFFFFu;
    HANDLE copy = NULL;
    HANDLE first = CreateWaitableTimerExW(NULL, NULL, 1, 0x100002);
    LONGLONG due = 0;
    put("copy timer=");
    SetLastError(MARK);
    did((DWORD)DuplicateHandle(me, first, me, &copy, 0, FALSE, 2));
    CloseHandle(first);
    SetLastError(MARK);
    did((DWORD)SetWaitableTimer(copy, &due, 0, NULL, NULL, FALSE));
    SetLastError(MARK);
    did(WaitForSingleObject(copy, 2000));
    SetLastError(MARK);
    did((DWORD)CancelWaitableTimer(copy));
    CloseHandle(copy);
    put("\r\ncopy event=");
    first = CreateEventExW(NULL, NULL, 2, 0x100000);
    SetLastError(MARK);
    did((DWORD)DuplicateHandle(me, first, me, &copy, 0, FALSE, 2));
    SetLastError(MARK);
    did((DWORD)ResetEvent(copy));
    SetLastError(MARK);
    did(WaitForSingleObject(copy, 0));
    CloseHandle(copy);
    CloseHandle(first);
    put("\r\n");
}

static HANDLE gate;
static HANDLE ready;

/* 起きたら 1、時間切れなら 0 で終わる。 */
static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    ReleaseSemaphore(ready, 1, NULL);
    return WaitForSingleObject(gate, 1500) == 0;
}

/* 待つスレッドの無い PulseEvent と、三つのスレッドが待つ PulseEvent。 */
static void pulse(BOOL manual, BOOL initial) {
    HANDLE threads[3];
    DWORD i;
    DWORD sum = 0;
    gate = CreateEventW(NULL, manual, initial, NULL);
    ready = CreateSemaphoreW(NULL, 0, 9, NULL);
    put("pulse=");
    did((DWORD)manual);
    did((DWORD)initial);
    SetLastError(MARK);
    did((DWORD)PulseEvent(gate));
    did(WaitForSingleObject(gate, 0));
    for (i = 0; i < 3; i++) {
        threads[i] = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
        WaitForSingleObject(ready, INFINITE);
    }
    Sleep(300);
    SetLastError(MARK);
    did((DWORD)PulseEvent(gate));
    for (i = 0; i < 3; i++) {
        DWORD code = 9;
        WaitForSingleObject(threads[i], INFINITE);
        GetExitCodeThread(threads[i], &code);
        sum += code;
        CloseHandle(threads[i]);
    }
    did(sum);
    did(WaitForSingleObject(gate, 0));
    put("\r\n");
    CloseHandle(gate);
    CloseHandle(ready);
}

/* 20 回の待ちの長さ (ミリ秒)。period が 0 なら 1 ミリ秒の期限を毎回置き直し、0 でなければ一度だけ置いて周期で待つ。 */
static DWORD waited(HANDLE timer, LONG period) {
    LONGLONG due = -10000;
    LONGLONG begun;
    LONGLONG ended;
    LONGLONG frequency;
    DWORD i;
    QueryPerformanceFrequency(&frequency);
    QueryPerformanceCounter(&begun);
    for (i = 0; i < 20; i++) {
        if (period == 0 || i == 0) {
            SetWaitableTimer(timer, &due, period, NULL, NULL, FALSE);
        }
        WaitForSingleObject(timer, INFINITE);
    }
    QueryPerformanceCounter(&ended);
    return (DWORD)(ended - begun) / ((DWORD)frequency / 1000u);
}

/* 高分解能のタイマ (旗 2): 既定の割り込みの間隔のまま 20 回待った長さが、期限の和 least より短くなく、割り込みごとの長さ (312 ミリ秒) に
 * 届かないか。計算機が混んでいると待ちは延びるが、割り込みごとの待ちが縮むことは無いので、8 度のうちの最も短い長さで見分ける。 */
static void fine(void) {
    HANDLE timer = CreateWaitableTimerExW(NULL, NULL, 2, 0x1F0003);
    LONG period;
    for (period = 0; period <= 2; period += 2) {
        DWORD least = period == 0 ? 20 : 38;
        DWORD shortest = 0xFFFFFFFFu;
        DWORD turn;
        for (turn = 0; turn < 8 && shortest >= 156; turn++) {
            DWORD length = waited(timer, period);
            shortest = length < shortest ? length : shortest;
        }
        put(period == 0 ? "fine once=" : "\r\nfine cycle=");
        did(shortest >= least);
        did(shortest < 156);
    }
    put("\r\n");
    CloseHandle(timer);
}

void entry(void) {
    DWORD kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("syncex: start\r\n");
    for (kind = 0; kind < 4; kind++) {
        creates(kind);
        opens(kind, "", 1);
        names(kind);
    }
    kinds();
    states();
    ansi();
    orders();
    nested();
    others();
    inherits();
    mappings();
    copies();
    opens(1, "held ", 0);
    fine();
    pulse(FALSE, FALSE);
    pulse(TRUE, FALSE);
    pulse(TRUE, TRUE);
    put("syncex: end\r\n");
    ExitProcess(42);
}
