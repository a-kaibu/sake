/*
 * 進みを知らせるファイルの写しの縦断シナリオ (kernel32 の CopyFileExA・CopyFileExW)。
 *
 * 手続きの呼び出しごとの値と、呼ばれた時点で写し先・写し元に何ができるか、手続きの答え (1 から 4) と取り消しの印が
 * 残す写し先の長さと中身を書く。中身は 1 MiB ごとに違うバイト (A, B, C, …) で、写し先の 1 MiB の境の前後の
 * バイトを読む (0 は `.`、無ければ `-`)。
 */
#include "out.h"
#include "sehseen.h"

typedef unsigned short WCHAR;
typedef unsigned long long LARGE;
typedef DWORD(WINAPI *PROGRESS)(LARGE total, LARGE copied, LARGE stream_size, LARGE stream_copied, DWORD stream, DWORD reason, HANDLE from, HANDLE to, LPVOID data);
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
typedef struct {
    DWORD internal;
    DWORD internal_high;
    DWORD offset;
    DWORD offset_high;
    HANDLE event;
} OVERLAPPED;

IMPORT BOOL WINAPI CopyFileExA(LPCSTR from, LPCSTR to, PROGRESS progress, LPVOID data, BOOL *cancel, DWORD flags);
IMPORT BOOL WINAPI CopyFileExW(const WCHAR *from, const WCHAR *to, PROGRESS progress, LPVOID data, BOOL *cancel, DWORD flags);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *information);
IMPORT BOOL WINAPI GetOverlappedResult(HANDLE file, OVERLAPPED *overlapped, DWORD *done, BOOL wait);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);

#define MARK 1234u
#define BLOCK 0x100000u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

/* 1 MiB ごとのバイトを 4 つずつ詰める (1 つずつだと命令の上限を超える)。 */
static DWORD buffer[0x4000];
/* 呼び出しで何を書くか (0 は呼び出しの値だけ、1 は写し先の様子も、2 は何も書かない)。 */
static DWORD detail;
/* `verdict_at` 回目 (0 から) の呼び出しから `verdict` を答える。 */
static DWORD verdict;
static DWORD verdict_at;
static DWORD made;
/* この回の呼び出しで取り消しの印を立てる。 */
static DWORD cancel_at;
static BOOL canceled;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void returned(const char *name, DWORD value) {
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

/* 長さ `size`、1 MiB ごとに 'A' から 1 つずつ進むバイトのファイルを作る。 */
static void make(const char *name, DWORD size) {
    DWORD done;
    DWORD at;
    DWORD i;
    DWORD filled = 0xFFFFFFFFu;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    for (at = 0; at < size; at += sizeof buffer) {
        DWORD block = at / BLOCK;
        if (block != filled) {
            for (i = 0; i < COUNT(buffer); i++) {
                buffer[i] = (DWORD)('A' + block) * 0x01010101u;
            }
            filled = block;
        }
        WriteFile(file, buffer, size - at < sizeof buffer ? size - at : (DWORD)sizeof buffer, &done, NULL);
    }
    CloseHandle(file);
}

/* `name` の長さと、1 MiB の境の前後のバイト。開けなければそのエラー。 */
static void look(const char *name) {
    static const DWORD PLACES[] = {0, BLOCK - 1, BLOCK, 2 * BLOCK - 1, 2 * BLOCK, 0x280000u - 1};
    char seen[COUNT(PLACES) + 1];
    unsigned char byte;
    DWORD done;
    DWORD i;
    HANDLE file = CreateFileA(name, GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        put_value(" shut", GetLastError());
        return;
    }
    put_value(" size", GetFileSize(file, NULL));
    for (i = 0; i < COUNT(PLACES); i++) {
        byte = 0;
        done = 0;
        SetFilePointer(file, (LONG)PLACES[i], NULL, 0);
        ReadFile(file, &byte, 1, &done, NULL);
        seen[i] = done == 0 ? '-' : byte == 0 ? '.' : (char)byte;
    }
    seen[COUNT(PLACES)] = 0;
    put(" [");
    put(seen);
    put("]");
    CloseHandle(file);
}

static void opened(const char *name, const char *path, DWORD access, DWORD share) {
    HANDLE file = CreateFileA(path, access, share, NULL, OPEN_EXISTING, 0, NULL);
    put_value(name, file == INVALID_HANDLE_VALUE ? GetLastError() : 0);
    CloseHandle(file);
}

/* 手続きに渡ったハンドルの長さと位置と、そのハンドルから読める 1 MiB の境の前後のバイト (位置は読んだままにする)。 */
static void handle(const char *name, HANDLE file) {
    static const DWORD PLACES[] = {0, BLOCK - 1, BLOCK, 2 * BLOCK - 1, 2 * BLOCK, 0x280000u - 1};
    char seen[COUNT(PLACES) + 1];
    unsigned char byte;
    DWORD done;
    DWORD i;
    put_value(name, GetFileSize(file, NULL));
    put_value(" at", SetFilePointer(file, 0, NULL, 1));
    put_value(" type", GetFileType(file));
    for (i = 0; i < COUNT(PLACES); i++) {
        byte = 0;
        done = 0;
        OVERLAPPED at = {0, 0, 0, 0, NULL};
        at.offset = PLACES[i];
        SetLastError(0);
        if (!ReadFile(file, &byte, 1, NULL, &at) && GetLastError() != 997) {
            seen[i] = '-';
            continue;
        }
        GetOverlappedResult(file, &at, &done, TRUE);
        seen[i] = done == 0 ? '-' : byte == 0 ? '.' : (char)byte;
    }
    seen[COUNT(PLACES)] = 0;
    put(" [");
    put(seen);
    put("]");
    put_value(" read", GetLastError());
}

static DWORD WINAPI progress(LARGE total, LARGE copied, LARGE stream_size, LARGE stream_copied, DWORD stream, DWORD reason, HANDLE from, HANDLE to, LPVOID data) {
    DWORD error = GetLastError();
    DWORD index = made++;
    if (detail != 2) {
        put_value("  call total", (DWORD)total);
        put_value(" copied", (DWORD)copied);
        put_value(" stream", (DWORD)stream_size);
        put_value(":", (DWORD)stream_copied);
        put_value(" number", stream);
        put_value(" reason", reason);
        put_value(" data", (DWORD)data);
        put_value(" error", error);
        put("\r\n");
    }
    if (detail == 1) {
        put("   ");
        look((const char *)"copyex\\to");
        handle(" from", from);
        handle(" to", to);
        opened(" write.to", "copyex\\to", GENERIC_WRITE, 7);
        opened(" alone.to", "copyex\\to", GENERIC_READ, 0);
        opened(" write.from", "copyex\\large", GENERIC_WRITE, 7);
        opened(" read.from", "copyex\\large", GENERIC_READ, 1);
        put_value(" delete.to", DeleteFileA("copyex\\to") ? 0 : GetLastError());
        put_value(" attributes", GetFileAttributesA("copyex\\to"));
        put("\r\n");
    }
    if (index == cancel_at) {
        canceled = TRUE;
    }
    SetLastError(4321);
    return index >= verdict_at ? verdict : 0;
}

static void reset(void) {
    detail = 0;
    verdict = 0;
    verdict_at = 0;
    made = 0;
    cancel_at = 0xFFFFFFFFu;
    canceled = FALSE;
}

static void copy(const char *name, const char *from, const char *to, PROGRESS call, BOOL *cancel, DWORD flags) {
    BOOL done;
    put("copy ");
    put(name);
    put_value(" flags", flags);
    put("\r\n");
    made = 0;
    SetLastError(MARK);
    done = CopyFileExA(from, to, call, (LPVOID)77, cancel, flags);
    returned("  answer", (DWORD)done);
    look(to);
    put("\r\n");
}

static void lengths(void) {
    static const DWORD SIZES[] = {0, 1, 0xFFFF, 0x10001, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK, 4 * BLOCK + 3};
    DWORD i;
    for (i = 0; i < COUNT(SIZES); i++) {
        reset();
        make("copyex\\size", SIZES[i]);
        copy("length", "copyex\\size", "copyex\\to", progress, NULL, 0);
        DeleteFileA("copyex\\to");
    }
}

static void during(void) {
    reset();
    detail = 1;
    copy("during", "copyex\\large", "copyex\\to", progress, NULL, 0);
    DeleteFileA("copyex\\to");
    reset();
    detail = 1;
    make("copyex\\to", 0x300000u);
    copy("during over longer", "copyex\\large", "copyex\\to", progress, NULL, 0);
    DeleteFileA("copyex\\to");
}

static void verdicts(void) {
    static const DWORD FLAGS[] = {0, 2};
    DWORD kind;
    DWORD flag;
    DWORD at;
    DWORD over;
    for (flag = 0; flag < COUNT(FLAGS); flag++) {
        for (kind = 1; kind <= 4; kind++) {
            for (at = 0; at <= 3; at++) {
                for (over = 0; over < 2; over++) {
                    reset();
                    verdict = kind;
                    verdict_at = at;
                    if (over) {
                        make("copyex\\to", 3);
                    }
                    put_value("verdict", kind);
                    put_value(" at", at);
                    put_value(" over", over);
                    put(" ");
                    copy("verdict", "copyex\\large", "copyex\\to", progress, NULL, FLAGS[flag]);
                    DeleteFileA("copyex\\to");
                }
            }
        }
    }
}

static void cancels(void) {
    DWORD at;
    for (at = 0; at <= 3; at++) {
        reset();
        cancel_at = at;
        put_value("cancel at", at);
        put(" ");
        copy("cancel", "copyex\\large", "copyex\\to", progress, &canceled, 0);
        DeleteFileA("copyex\\to");
    }
    reset();
    canceled = TRUE;
    copy("canceled before", "copyex\\large", "copyex\\to", progress, &canceled, 0);
    DeleteFileA("copyex\\to");
    reset();
    canceled = TRUE;
    copy("canceled without progress", "copyex\\large", "copyex\\to", NULL, &canceled, 0);
    DeleteFileA("copyex\\to");
    reset();
    canceled = TRUE;
    make("copyex\\to", 3);
    copy("canceled onto a file", "copyex\\large", "copyex\\to", NULL, &canceled, 0);
    DeleteFileA("copyex\\to");
}

/* 触れない番地の取り消しの印。 */
static PROGRESS faulting_progress;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    (void)ctx;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void copy_unreadable(void) {
    SetLastError(MARK);
    returned(" result", (DWORD)CopyFileExA("copyex\\large", "copyex\\to", faulting_progress, NULL, (BOOL *)0x1000, 0));
}

static void faults(void) {
    static const PROGRESS HOW[] = {NULL, progress};
    DWORD i;
    for (i = 0; i < COUNT(HOW); i++) {
        Registration frame;
        reset();
        detail = 2;
        faulting_progress = HOW[i];
        put_value("cancel unreadable", i);
        if (attempt(&frame, on_fault, copy_unreadable) != 0) {
            put_value(" raised", seen.code);
            put_value(" write", seen.info[0]);
            put_value(" at", seen.info[1]);
        }
        put_value(" calls", made);
        look("copyex\\to");
        returned(" delete", (DWORD)DeleteFileA("copyex\\to"));
        put("\r\n");
    }
}

/* 止めた写しを、同じ旗でもう一度写す。 */
static void restarts(void) {
    static const DWORD AGAIN[] = {0, 1, 2, 3};
    DWORD i;
    for (i = 0; i < COUNT(AGAIN); i++) {
        reset();
        verdict = 2;
        verdict_at = 1;
        copy("stopped", "copyex\\large", "copyex\\to", progress, NULL, 2);
        reset();
        copy("again", "copyex\\large", "copyex\\to", progress, NULL, AGAIN[i]);
        DeleteFileA("copyex\\to");
    }
}

/* 写し先や写し元を開いたまま写す。 */
static void holds(void) {
    static const DWORD ACCESS[] = {0, GENERIC_READ, GENERIC_WRITE};
    static const DWORD SHARES[] = {0, 1, 3, 7};
    static const char *const HELD[] = {"copyex\\size", "copyex\\to"};
    DWORD which;
    DWORD access;
    DWORD share;
    for (which = 0; which < COUNT(HELD); which++) {
        for (access = 0; access < COUNT(ACCESS); access++) {
            for (share = 0; share < COUNT(SHARES); share++) {
                HANDLE file;
                reset();
                detail = 2;
                make("copyex\\to", 3);
                file = CreateFileA(HELD[which], ACCESS[access], SHARES[share], NULL, OPEN_EXISTING, 0, NULL);
                put_value("hold", which);
                put_value(" access", ACCESS[access]);
                put_value(" share", SHARES[share]);
                SetLastError(MARK);
                returned(" copy", (DWORD)CopyFileExA("copyex\\size", "copyex\\to", progress, NULL, NULL, 0));
                put_value(" calls", made);
                put("\r\n");
                CloseHandle(file);
                DeleteFileA("copyex\\to");
            }
        }
    }
}

static void marks(void) {
    INFORMATION from;
    INFORMATION to;
    HANDLE file;
    reset();
    detail = 2;
    make("copyex\\marked", 5);
    SetFileAttributesA("copyex\\marked", 1);
    copy("read only source", "copyex\\marked", "copyex\\to", progress, NULL, 0);
    put_value("  attributes", GetFileAttributesA("copyex\\to"));
    file = CreateFileA("copyex\\marked", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    GetFileInformationByHandle(file, &from);
    CloseHandle(file);
    file = CreateFileA("copyex\\to", GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    GetFileInformationByHandle(file, &to);
    CloseHandle(file);
    put_value(" same written", from.times[4] == to.times[4] && from.times[5] == to.times[5]);
    put("\r\n");
    SetFileAttributesA("copyex\\to", 0x80);
    DeleteFileA("copyex\\to");
    SetFileAttributesA("copyex\\marked", 0x80);
    DeleteFileA("copyex\\marked");
    reset();
    detail = 2;
    SetLastError(MARK);
    returned("wide", (DWORD)CopyFileExW(widened("copyex\\size"), widened("copyex\\to"), progress, NULL, &canceled, 0));
    put_value(" calls", made);
    look("copyex\\to");
    put("\r\n");
    DeleteFileA("copyex\\to");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("copyex: start\r\n");
    CreateDirectoryA("copyex", NULL);
    make("copyex\\large", 0x280000u);
    lengths();
    during();
    verdicts();
    cancels();
    faults();
    restarts();
    holds();
    marks();
    DeleteFileA("copyex\\size");
    DeleteFileA("copyex\\large");
    returned("clean", (DWORD)RemoveDirectoryA("copyex"));
    put("\r\ncopyex: end\r\n");
    ExitProcess(42);
}
