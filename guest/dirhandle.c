/* FILE_FLAG_BACKUP_SEMANTICS を付けて CreateFileA で開くディレクトリのハンドル。開けるか、種類・情報・時刻、
 * 写し、共有の衝突、開いたままの削除と改名の答えと最後のエラーを書く。 */
#include "out.h"

IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI MoveFileA(const char *from, const char *to);
IMPORT DWORD WINAPI GetFileType(HANDLE file);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, void *information);
IMPORT BOOL WINAPI SetFileTime(HANDLE file, const void *created, const void *accessed, const void *written);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, void *created, void *accessed, void *written);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE source, HANDLE to, HANDLE *target, DWORD access, BOOL inherit,
                                   DWORD options);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define BACKUP 0x02000000u
#define DIRECTORY_NAME "dh.dir"
#define MARK 1234u

typedef struct {
    DWORD low;
    DWORD high;
} Time;

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static HANDLE open_dir(const char *name, DWORD access, DWORD share, DWORD how, DWORD flags) {
    HANDLE handle;
    SetLastError(MARK);
    handle = CreateFileA(name, access, share, NULL, how, flags, NULL);
    result(" opened", handle != INVALID_HANDLE_VALUE);
    return handle;
}

static void close_if(HANDLE handle) {
    if (handle != INVALID_HANDLE_VALUE) {
        CloseHandle(handle);
    }
}

static void opens(void) {
    static const DWORD ACCESS[] = {0, GENERIC_READ, GENERIC_WRITE, 0x100, GENERIC_READ | GENERIC_WRITE};
    static const DWORD HOW[] = {1, 2, 3, 4};
    DWORD i;
    for (i = 0; i < sizeof ACCESS / sizeof ACCESS[0]; i++) {
        line("access", ACCESS[i]);
        close_if(open_dir(DIRECTORY_NAME, ACCESS[i], 7, 3, BACKUP));
    }
    for (i = 0; i < sizeof HOW / sizeof HOW[0]; i++) {
        line("how", HOW[i]);
        close_if(open_dir(DIRECTORY_NAME, GENERIC_READ, 7, HOW[i], BACKUP));
    }
    line("truncate", 0);
    close_if(open_dir(DIRECTORY_NAME, GENERIC_WRITE, 7, 5, BACKUP));
    line("plain", 0);
    close_if(open_dir(DIRECTORY_NAME, GENERIC_READ, 7, 3, 0x80));
    for (i = 0; i < sizeof HOW / sizeof HOW[0]; i++) {
        line("plain.how", HOW[i]);
        close_if(open_dir(DIRECTORY_NAME, GENERIC_WRITE, 7, HOW[i], 0x80));
    }
    line("plain.truncate", 0);
    close_if(open_dir(DIRECTORY_NAME, GENERIC_WRITE, 7, 5, 0x80));
}

static void information(HANDLE handle) {
    DWORD words[13];
    SetLastError(MARK);
    result("type", GetFileType(handle));
    result("information", (DWORD)GetFileInformationByHandle(handle, words));
    line(" attributes", words[0]);
    line(" size.high", words[8]);
    line(" size.low", words[9]);
    line(" links", words[10]);
}

static void times(void) {
    static const Time WRITTEN = {0x12340000u, 0x01D00000u};
    Time read_back;
    HANDLE writer = open_dir(DIRECTORY_NAME, GENERIC_WRITE, 7, 3, BACKUP);
    HANDLE reader = open_dir(DIRECTORY_NAME, GENERIC_READ, 7, 3, BACKUP);
    HANDLE copy = INVALID_HANDLE_VALUE;
    result("settime.reader", (DWORD)SetFileTime(reader, NULL, NULL, &WRITTEN));
    result("settime.writer", (DWORD)SetFileTime(writer, NULL, NULL, &WRITTEN));
    read_back.low = 0;
    read_back.high = 0;
    result("gettime", (DWORD)GetFileTime(reader, NULL, NULL, &read_back));
    line(" low", read_back.low);
    line(" high", read_back.high);
    result("duplicate", (DWORD)DuplicateHandle(GetCurrentProcess(), writer, GetCurrentProcess(), &copy, 0, FALSE, 2));
    close_if(writer);
    result("settime.copy", (DWORD)SetFileTime(copy, NULL, NULL, &WRITTEN));
    information(copy);
    close_if(copy);
    close_if(reader);
}

static void sharing(void) {
    HANDLE first;
    line("share", 0);
    first = open_dir(DIRECTORY_NAME, GENERIC_READ, 0, 3, BACKUP);
    close_if(open_dir(DIRECTORY_NAME, GENERIC_READ, 7, 3, BACKUP));
    close_if(open_dir(DIRECTORY_NAME, 0x100, 7, 3, BACKUP));
    close_if(first);
    line("share", 3);
    first = open_dir(DIRECTORY_NAME, GENERIC_READ, 3, 3, BACKUP);
    SetLastError(MARK);
    result("remove", (DWORD)RemoveDirectoryA(DIRECTORY_NAME));
    result("move", (DWORD)MoveFileA(DIRECTORY_NAME, "dh.moved"));
    close_if(first);
    result("move.closed", (DWORD)MoveFileA(DIRECTORY_NAME, "dh.moved"));
    result("remove.closed", (DWORD)RemoveDirectoryA("dh.moved"));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(DIRECTORY_NAME, NULL);
    opens();
    {
        HANDLE handle = open_dir(DIRECTORY_NAME, GENERIC_READ, 7, 3, BACKUP);
        information(handle);
        close_if(handle);
    }
    times();
    sharing();
    ExitProcess(42);
}
