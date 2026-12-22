/*
 * ファイルの写し・別名・錠・ハンドルの情報の残りの縦断シナリオ (kernel32 の CopyFileExA・CopyFileExW・CreateHardLinkA・
 * CreateHardLinkW・CreateSymbolicLinkA・LockFileEx・UnlockFileEx・GetFileInformationByHandleEx・QueryDosDeviceA・
 * QueryDosDeviceW)。
 *
 * - copy: 旗ごとの答えと、進みの手続きに渡る値・手続きの答え (0 から 4)・取り消しの印。
 * - link: 在る先・無い元・ディレクトリ・別の名前からの中身と数。消した後の残り。
 * - lock: 旗 (排他 2・すぐ諦める 1) の組と、二つのハンドルからの重なり。外すときの範囲。
 * - info: 情報の種類 (0 から 0x20) と大きさごとの答え。
 * - device: ドライブの名前・無い名前・小さい入れ物。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long LARGE;
typedef DWORD(WINAPI *PROGRESS)(LARGE total, LARGE copied, LARGE stream_size, LARGE stream_copied, DWORD stream, DWORD reason, HANDLE from, HANDLE to, LPVOID data);
typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

IMPORT BOOL WINAPI CopyFileExA(LPCSTR from, LPCSTR to, PROGRESS progress, LPVOID data, BOOL *cancel, DWORD flags);
IMPORT BOOL WINAPI CopyFileExW(const WCHAR *from, const WCHAR *to, PROGRESS progress, LPVOID data, BOOL *cancel, DWORD flags);
IMPORT BOOL WINAPI CreateHardLinkA(LPCSTR name, LPCSTR existing, LPVOID security);
IMPORT BOOL WINAPI CreateHardLinkW(const WCHAR *name, const WCHAR *existing, LPVOID security);
IMPORT unsigned char WINAPI CreateSymbolicLinkA(LPCSTR name, LPCSTR target, DWORD flags);
IMPORT BOOL WINAPI LockFileEx(HANDLE file, DWORD flags, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI UnlockFileEx(HANDLE file, DWORD reserved, DWORD low, DWORD high, OVERLAPPED *overlapped);
IMPORT BOOL WINAPI GetFileInformationByHandleEx(HANDLE file, DWORD kind, LPVOID data, DWORD size);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *information);
IMPORT DWORD WINAPI QueryDosDeviceA(LPCSTR name, char *path, DWORD size);
IMPORT DWORD WINAPI QueryDosDeviceW(const WCHAR *name, WCHAR *path, DWORD size);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static char buffer[0x2000];
static DWORD verdict;
static DWORD verdict_at;
static BOOL quiet;
static BOOL canceled;
static BOOL cancel_inside;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[2][300];
    static DWORD turn;
    DWORD i;
    turn ^= 1;
    for (i = 0; text[i] != 0; i++) {
        wide[turn][i] = (unsigned char)text[i];
    }
    wide[turn][i] = 0;
    return wide[turn];
}

static void make(const char *name, DWORD size) {
    DWORD done;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    while (size != 0) {
        DWORD now = size < sizeof buffer ? size : sizeof buffer;
        WriteFile(file, buffer, now, &done, NULL);
        size -= now;
    }
    CloseHandle(file);
}

static DWORD size_of(const char *name) {
    HANDLE file = CreateFileA(name, 0, 7, NULL, OPEN_EXISTING, 0, NULL);
    DWORD size = file == INVALID_HANDLE_VALUE ? 0xFFFFFFFFu : GetFileSize(file, NULL);
    CloseHandle(file);
    return size;
}

static DWORD WINAPI progress(LARGE total, LARGE copied, LARGE stream_size, LARGE stream_copied, DWORD stream, DWORD reason, HANDLE from, HANDLE to, LPVOID data) {
    if (!quiet) {
        put_value("  call total", (DWORD)total);
        put_value(" copied", (DWORD)copied);
        put_value(" stream", (DWORD)stream_size);
        put_value(":", (DWORD)stream_copied);
        put_value(" number", stream);
        put_value(" reason", reason);
        put_value(" files", from != NULL && to != NULL && from != INVALID_HANDLE_VALUE && to != INVALID_HANDLE_VALUE);
        put_value(" data", (DWORD)data);
        put_value(" error", GetLastError());
        put("\r\n");
    }
    if (cancel_inside) {
        canceled = TRUE;
    }
    return reason >= verdict_at || copied >= verdict_at ? verdict : 0;
}

static void copy(const char *name, const char *from, const char *to, PROGRESS call, BOOL *cancel, DWORD flags) {
    BOOL done;
    put("copy ");
    put(name);
    put_value(" flags", flags);
    put("\r\n");
    SetLastError(MARK);
    done = CopyFileExA(from, to, call, (LPVOID)77, cancel, flags);
    answer("  answer", (DWORD)done);
    put_value(" size", size_of(to));
    put_value(" from", size_of(from));
    put("\r\n");
}

static void copies(void) {
    DWORD i;
    make("link\\a", 5);
    make("link\\empty", 0);
    make("link\\large", 0x280000);
    copy("plain", "link\\a", "link\\b", progress, NULL, 0);
    copy("over", "link\\a", "link\\b", progress, NULL, 1);
    copy("empty", "link\\empty", "link\\b", progress, NULL, 0);
    copy("large", "link\\large", "link\\b", progress, NULL, 0);
    copy("missing", "link\\none", "link\\c", progress, NULL, 0);
    copy("same", "link\\a", "link\\a", progress, NULL, 0);
    for (i = 1; i != 0x10000; i *= 2) {
        copy("flag", "link\\a", "link\\c", NULL, NULL, i);
        DeleteFileA("link\\c");
    }
    copy("flag", "link\\a", "link\\c", NULL, NULL, 0x80000000u);
    DeleteFileA("link\\c");
    for (verdict = 1; verdict < 5; verdict++) {
        verdict_at = 0;
        copy("verdict at first", "link\\large", "link\\c", progress, NULL, 0);
        DeleteFileA("link\\c");
        verdict_at = 2;
        copy("verdict later", "link\\large", "link\\c", progress, NULL, 0);
        DeleteFileA("link\\c");
    }
    verdict = 2;
    verdict_at = 2;
    copy("restartable stopped", "link\\large", "link\\c", progress, NULL, 2);
    verdict = 0;
    copy("restartable again", "link\\large", "link\\c", progress, NULL, 2);
    canceled = TRUE;
    copy("canceled before", "link\\a", "link\\c", progress, &canceled, 0);
    DeleteFileA("link\\c");
    canceled = FALSE;
    cancel_inside = TRUE;
    copy("canceled inside", "link\\large", "link\\c", progress, &canceled, 0);
    DeleteFileA("link\\c");
    canceled = FALSE;
    cancel_inside = FALSE;
    quiet = TRUE;
    SetLastError(MARK);
    answer("copy wide", (DWORD)CopyFileExW(widened("link\\a"), widened("link\\c"), progress, NULL, &canceled, 0));
    put_value(" size", size_of("link\\c"));
    put("\r\n");
    DeleteFileA("link\\b");
    DeleteFileA("link\\c");
}

static void linked(const char *name) {
    INFORMATION information;
    HANDLE file = CreateFileA(name, 0, 7, NULL, OPEN_EXISTING, 0x02000000, NULL);
    information.links = 0xFFFFFFFFu;
    if (file != INVALID_HANDLE_VALUE) {
        GetFileInformationByHandle(file, &information);
        CloseHandle(file);
    }
    put_value(" links", information.links);
}

static void links(void) {
    static const char *const PAIRS[][2] = {{"link\\hard", "link\\a"}, {"link\\hard", "link\\a"}, {"link\\hard2", "link\\none"}, {"link\\hard2", "link"}, {"none\\hard2", "link\\a"}, {"link\\sub", "link\\a"}, {"", "link\\a"}, {"link\\hard2", ""}, {"link\\hard3", "link\\hard"}};
    DWORD i;
    DWORD done;
    HANDLE file;
    for (i = 0; i < COUNT(PAIRS); i++) {
        put("link [");
        put(PAIRS[i][0]);
        put("] [");
        put(PAIRS[i][1]);
        put("]");
        SetLastError(MARK);
        answer(" result", (DWORD)CreateHardLinkA(PAIRS[i][0], PAIRS[i][1], NULL));
        linked("link\\a");
        put("\r\n");
    }
    file = CreateFileA("link\\hard", GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    WriteFile(file, "0123456789", 10, &done, NULL);
    CloseHandle(file);
    put_value("link shared size", size_of("link\\a"));
    SetFileAttributesA("link\\hard", 1);
    put_value(" attributes", GetFileAttributesA("link\\a"));
    SetLastError(MARK);
    answer(" read only", (DWORD)CreateHardLinkW(widened("link\\hard4"), widened("link\\a"), NULL));
    linked("link\\a");
    SetFileAttributesA("link\\a", 0x80);
    DeleteFileA("link\\a");
    linked("link\\hard");
    put_value(" left", size_of("link\\hard"));
    file = CreateFileA("link\\hard", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    SetLastError(MARK);
    answer(" exclusive", (DWORD)CreateHardLinkA("link\\hard5", "link\\hard", NULL));
    SetLastError(MARK);
    answer(" other name", (DWORD)CreateFileA("link\\hard3", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL) != 0xFFFFFFFFu);
    CloseHandle(file);
    put("\r\n");
    for (i = 0; i < 5; i++) {
        SetLastError(MARK);
        put_value("symbolic flags", i);
        answer(" result", CreateSymbolicLinkA("link\\symbolic", "hard", i));
        put_value(" attributes", GetFileAttributesA("link\\symbolic"));
        put_value(" size", size_of("link\\symbolic"));
        put("\r\n");
        DeleteFileA("link\\symbolic");
        RemoveDirectoryA("link\\symbolic");
    }
    DeleteFileA("link\\hard");
    DeleteFileA("link\\hard2");
    DeleteFileA("link\\hard3");
    DeleteFileA("link\\hard4");
    DeleteFileA("link\\hard5");
}

static OVERLAPPED *at(DWORD offset) {
    static OVERLAPPED overlapped;
    overlapped.internal = overlapped.internal_high = 0x55;
    overlapped.offset = offset;
    overlapped.offset_high = 0;
    overlapped.event = NULL;
    return &overlapped;
}

static void locks(void) {
    HANDLE one;
    HANDLE two;
    HANDLE reading;
    DWORD first;
    DWORD second;
    DWORD done;
    OVERLAPPED *used;
    make("link\\locked", 16);
    one = CreateFileA("link\\locked", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
    two = CreateFileA("link\\locked", GENERIC_READ | GENERIC_WRITE, 3, NULL, OPEN_EXISTING, 0, NULL);
    reading = CreateFileA("link\\locked", GENERIC_READ, 3, NULL, OPEN_EXISTING, 0, NULL);
    for (first = 1; first < 4; first += 2) {
        for (second = 1; second < 4; second += 2) {
            put_value("lock first", first);
            put_value(" second", second);
            SetLastError(MARK);
            used = at(0);
            answer(" one", (DWORD)LockFileEx(one, first, 0, 8, 0, used));
            put_value(" internal", used->internal);
            put_value(":", used->internal_high);
            SetLastError(MARK);
            used = at(4);
            answer(" two", (DWORD)LockFileEx(two, second, 0, 8, 0, used));
            put_value(" internal", used->internal);
            put_value(":", used->internal_high);
            SetLastError(MARK);
            answer(" again", (DWORD)LockFileEx(one, second, 0, 8, 0, at(0)));
            SetLastError(MARK);
            answer(" read", (DWORD)ReadFile(two, buffer, 4, &done, at(0)));
            SetLastError(MARK);
            answer(" write", (DWORD)WriteFile(two, "abcd", 4, &done, at(0)));
            SetLastError(MARK);
            answer(" own write", (DWORD)WriteFile(one, "abcd", 4, &done, at(0)));
            SetLastError(MARK);
            answer(" unlock partly", (DWORD)UnlockFileEx(one, 0, 4, 0, at(0)));
            SetLastError(MARK);
            answer(" unlock", (DWORD)UnlockFileEx(one, 0, 8, 0, at(0)));
            SetLastError(MARK);
            answer(" unlock more", (DWORD)UnlockFileEx(one, 0, 8, 0, at(0)));
            SetLastError(MARK);
            answer(" unlock two", (DWORD)UnlockFileEx(two, 0, 8, 0, at(4)));
            UnlockFileEx(one, 0, 8, 0, at(0));
            put("\r\n");
        }
    }
    for (first = 0; first < 16; first++) {
        put_value("lock flags", first);
        SetLastError(MARK);
        answer(" result", (DWORD)LockFileEx(one, first, 0, 1, 0, at(first * 2)));
        SetLastError(MARK);
        answer(" reading", (DWORD)LockFileEx(reading, first | 1, 0, 1, 0, at(first * 2 + 1)));
        SetLastError(MARK);
        answer(" other", (DWORD)LockFileEx(two, 1, 0, 1, 0, at(first * 2)));
        put("\r\n");
    }
    SetLastError(MARK);
    answer("lock reserved", (DWORD)LockFileEx(one, 1, 1, 1, 0, at(100)));
    SetLastError(MARK);
    answer(" unlock reserved", (DWORD)UnlockFileEx(one, 1, 1, 0, at(100)));
    SetLastError(MARK);
    answer(" empty", (DWORD)LockFileEx(one, 3, 0, 0, 0, at(200)));
    SetLastError(MARK);
    answer(" empty again", (DWORD)LockFileEx(two, 3, 0, 0, 0, at(200)));
    SetLastError(MARK);
    answer(" over empty", (DWORD)LockFileEx(two, 3, 0, 8, 0, at(196)));
    SetLastError(MARK);
    answer(" end", (DWORD)LockFileEx(one, 3, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, at(300)));
    SetLastError(MARK);
    answer(" null", (DWORD)LockFileEx(NULL, 3, 0, 1, 0, at(0)));
    put("\r\n");
    CloseHandle(one);
    CloseHandle(two);
    CloseHandle(reading);
    DeleteFileA("link\\locked");
}

static void infos(void) {
    static const DWORD SIZES[] = {0, 1, 4, 8, 16, 24, 28, 32, 40, 0x400};
    static DWORD data[0x100];
    const char *names[2] = {"link\\info", "link\\sub"};
    DWORD which;
    DWORD kind;
    DWORD i;
    DWORD k;
    make("link\\info", 5000);
    for (which = 0; which < 2; which++) {
        HANDLE file = CreateFileA(names[which], GENERIC_READ, 7, NULL, OPEN_EXISTING, 0x02000000, NULL);
        for (kind = 0; kind < 0x20; kind++) {
            put("info ");
            put(names[which]);
            put_value(" kind", kind);
            for (i = 0; i < COUNT(SIZES); i++) {
                DWORD touched = 0;
                BOOL done;
                for (k = 0; k < COUNT(data); k++) {
                    data[k] = 0xCDCDCDCDu;
                }
                SetLastError(MARK);
                done = GetFileInformationByHandleEx(file, kind, data, SIZES[i]);
                k = GetLastError();
                put(" ");
                put_hex(done ? 0x80000000u | k : k);
                for (k = 0; k < COUNT(data); k++) {
                    if (data[k] != 0xCDCDCDCDu) {
                        touched = k + 1;
                    }
                }
                put(":");
                put_hex(touched);
            }
            put("\r\n");
            /* 変わらない値だけ: 標準の情報 (1)、名前 (2)、揃え (0x11)、記憶域 (0x10) は大きさだけ。 */
            if (kind == 1 || kind == 2 || kind == 9 || kind == 17) {
                put("info values");
                for (k = 0; k < 6; k++) {
                    put(" ");
                    put_hex(kind == 2 && k != 0 ? 0 : data[k]);
                }
                put("\r\n");
            }
        }
        CloseHandle(file);
    }
    SetLastError(MARK);
    answer("info null", (DWORD)GetFileInformationByHandleEx(NULL, 1, data, sizeof data));
    put("\r\n");
    DeleteFileA("link\\info");
}

static void devices(void) {
    static const char *const NAMES[] = {"C:", "c:", "C", "C:\\", "Q:", "NUL", "nul", "CON", "PIPE", "nothing here", ""};
    static const DWORD SIZES[] = {0, 1, 2, 5, 0x400};
    DWORD i;
    DWORD k;
    for (i = 0; i < COUNT(NAMES); i++) {
        put("device [");
        put(NAMES[i]);
        put("]");
        for (k = 0; k < COUNT(SIZES); k++) {
            buffer[0] = '~';
            buffer[1] = 0;
            SetLastError(MARK);
            answer(" result", QueryDosDeviceA(NAMES[i], buffer, SIZES[k]));
            put(" [");
            put(buffer);
            put("]");
        }
        SetLastError(MARK);
        answer(" wide", QueryDosDeviceW(widened(NAMES[i]), (WCHAR *)(void *)buffer, 0x400));
        put("\r\n");
    }
    SetLastError(MARK);
    answer("device all small", QueryDosDeviceA(NULL, buffer, 16));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filelink: start\r\n");
    CreateDirectoryA("link", NULL);
    CreateDirectoryA("link\\sub", NULL);
    copies();
    links();
    locks();
    infos();
    devices();
    DeleteFileA("link\\a");
    DeleteFileA("link\\empty");
    DeleteFileA("link\\large");
    RemoveDirectoryA("link\\sub");
    answer("clean", (DWORD)RemoveDirectoryA("link"));
    put("\r\nfilelink: end\r\n");
    ExitProcess(42);
}
