/* MoveFileWithProgressA・W で同じボリュームの中を移す。進み具合の関数を呼ぶか、答え、最後のエラー、
 * 移した後の元と先の有無を書く。 */
#include "out.h"

typedef unsigned short WCHAR;
typedef DWORD(WINAPI *Progress)(LONGLONG total, LONGLONG done, LONGLONG stream_total, LONGLONG stream_done, DWORD stream,
                                DWORD reason, HANDLE from, HANDLE to, void *data);
IMPORT BOOL WINAPI MoveFileWithProgressA(const char *from, const char *to, Progress progress, void *data, DWORD flags);
IMPORT BOOL WINAPI MoveFileWithProgressW(const WCHAR *from, const WCHAR *to, Progress progress, void *data, DWORD flags);
IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT BOOL WINAPI DeleteFileA(const char *name);

#define MARK 1234u

static DWORD calls;

static DWORD WINAPI count(LONGLONG total, LONGLONG done, LONGLONG stream_total, LONGLONG stream_done, DWORD stream,
                          DWORD reason, HANDLE from, HANDLE to, void *data) {
    (void)total;
    (void)done;
    (void)stream_total;
    (void)stream_done;
    (void)stream;
    (void)reason;
    (void)from;
    (void)to;
    (void)data;
    calls++;
    return 0;
}

static void create(const char *name) {
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    DWORD written = 0;
    WriteFile(file, "abc", 3, &written, NULL);
    CloseHandle(file);
}

static void report(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    put(" ok=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put(" calls=");
    put_hex(calls);
    put(" from=");
    put_hex(GetFileAttributesA("mp.from") != 0xFFFFFFFFu);
    put(" to=");
    put_hex(GetFileAttributesA("mp.to") != 0xFFFFFFFFu);
    put("\r\n");
    calls = 0;
    SetLastError(MARK);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    create("mp.from");
    SetLastError(MARK);
    report("a.plain", MoveFileWithProgressA("mp.from", "mp.to", count, NULL, 0));
    create("mp.from");
    SetLastError(MARK);
    report("a.exists", MoveFileWithProgressA("mp.from", "mp.to", count, NULL, 0));
    report("a.replace", MoveFileWithProgressA("mp.from", "mp.to", count, NULL, 1));
    create("mp.from");
    DeleteFileA("mp.to");
    SetLastError(MARK);
    report("w.copy_allowed", MoveFileWithProgressW(L"mp.from", L"mp.to", count, NULL, 2 | 8));
    create("mp.from");
    DeleteFileA("mp.to");
    SetLastError(MARK);
    report("w.no_progress", MoveFileWithProgressW(L"mp.from", L"mp.to", NULL, NULL, 2));
    report("w.missing", MoveFileWithProgressW(L"mp.from", L"mp.other", count, NULL, 0));
    {
        static const DWORD FLAGS[] = {0x2, 0x8, 0xA, 0xB, 0x9, 0x102, 0x10B};
        DWORD i;
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            create("mp.from");
            DeleteFileA("mp.to");
            SetLastError(MARK);
            line("flags", FLAGS[i]);
            report(" moved", MoveFileWithProgressW(L"mp.from", L"mp.to", count, NULL, FLAGS[i]));
        }
    }
    DeleteFileA("mp.to");
    ExitProcess(42);
}
