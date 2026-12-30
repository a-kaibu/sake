/* ntdll の NtSetInformationFile (FileBasicInformation) でファイルとディレクトリの時刻と属性を変える。返った NTSTATUS、
 * IO_STATUS_BLOCK、最後のエラーと、変えた後の時刻と属性を書く。 */
#include "out.h"

typedef unsigned long ULONG;

typedef struct {
    __UINTPTR_TYPE__ status;
    __UINTPTR_TYPE__ information;
} IOSB;

typedef struct {
    DWORD low;
    DWORD high;
} Time;

typedef struct {
    Time created, accessed, written, changed;
    DWORD attributes;
    DWORD padding;
} Basic;

IMPORT LONG WINAPI NtSetInformationFile(HANDLE file, IOSB *block, const void *information, ULONG length, ULONG kind);
#ifdef _WIN64
/* x64 の kernel32 の GetFileTime は呼べないので、同じ最後の書き込みの時刻を BY_HANDLE_FILE_INFORMATION から読む。 */
typedef struct {
    DWORD attributes;
    Time created, accessed, written;
    DWORD volume, size_high, size_low, links, index_high, index_low;
} Held;
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, Held *held);
static BOOL written_time(HANDLE file, Time *written) {
    Held held;
    if (!GetFileInformationByHandle(file, &held)) {
        return FALSE;
    }
    *written = held.written;
    return TRUE;
}
#else
IMPORT BOOL WINAPI GetFileTime(HANDLE file, Time *created, Time *accessed, Time *written);
static BOOL written_time(HANDLE file, Time *written) {
    return GetFileTime(file, NULL, NULL, written);
}
#endif
IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT BOOL WINAPI SetFileAttributesA(const char *name, DWORD attributes);

#define MARK 1234u
#define BACKUP 0x02000000u

static void basic(const char *name, HANDLE file, const char *path, DWORD attributes, ULONG length, DWORD written_low) {
    Basic info = {{0, 0}, {0, 0}, {0, 0}, {0, 0}, 0, 0};
    IOSB block = {MARK, MARK};
    Time read_back = {0, 0};
    LONG status;
    info.written.low = written_low;
    info.written.high = written_low ? 0x01D00000u : 0;
    info.attributes = attributes;
    SetLastError(MARK);
    status = NtSetInformationFile(file, &block, &info, length, 4);
    put(name);
    put(" status=");
    put_hex((DWORD)status);
    put(" block=");
    put_hex((DWORD)block.status);
    put(",");
    put_hex((DWORD)block.information);
    put(" error=");
    put_hex(GetLastError());
    if (written_time(file, &read_back) && written_low) {
        put(" written=");
        put_hex(read_back.low);
    }
    put(" attributes=");
    put_hex(GetFileAttributesA(path));
    put("\r\n");
}

void entry(void) {
    HANDLE file, reader, directory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    file = CreateFileA("nb.file", GENERIC_WRITE, 7, NULL, CREATE_ALWAYS, 0x80, NULL);
    reader = CreateFileA("nb.file", GENERIC_READ, 7, NULL, 3, 0x80, NULL);
    basic("time", file, "nb.file", 0, sizeof(Basic), 0x11110000u);
    basic("hidden", file, "nb.file", 0x2, sizeof(Basic), 0);
    basic("normal", file, "nb.file", 0x80, sizeof(Basic), 0);
    basic("keep", file, "nb.file", 0, sizeof(Basic), 0);
    basic("reader", reader, "nb.file", 0x1, sizeof(Basic), 0);
    basic("short", file, "nb.file", 0x1, 39, 0);
    CloseHandle(reader);
    CloseHandle(file);
    basic("closed", file, "nb.file", 0x1, sizeof(Basic), 0);
    CreateDirectoryA("nb.dir", NULL);
    directory = CreateFileA("nb.dir", GENERIC_WRITE, 7, NULL, 3, BACKUP, NULL);
    basic("dir.time", directory, "nb.dir", 0, sizeof(Basic), 0x22220000u);
    basic("dir.hidden", directory, "nb.dir", 0x2, sizeof(Basic), 0);
    basic("dir.temporary", directory, "nb.dir", 0x100, sizeof(Basic), 0);
    basic("dir.normal", directory, "nb.dir", 0x80, sizeof(Basic), 0);
    CloseHandle(directory);
    SetFileAttributesA("nb.file", 0x80);
    DeleteFileA("nb.file");
    RemoveDirectoryA("nb.dir");
    ExitProcess(42);
}
