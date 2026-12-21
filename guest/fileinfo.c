/*
 * 開いたファイルの情報と 64 ビットの位置の縦断シナリオ (kernel32 の GetFileInformationByHandle・SetFilePointerEx・
 * CreateFileW)。mono.dll はアセンブリを開いて情報を引き、Unity 5.6 は共有 7・アクセス 0x120089 で開いて位置を 64 ビットで動かす。
 *
 * 情報のうち、時刻・ボリュームの番号・ファイルの番号は実行のたびに変わるので、二つの名前とハンドルの間で同じか違うかだけを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD attributes;
    DWORD creation[2];
    DWORD access[2];
    DWORD write[2];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *info);
IMPORT BOOL WINAPI SetFilePointerEx(HANDLE file, LONGLONG distance, LONGLONG *position, DWORD method);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, DWORD *creation, DWORD *access, DWORD *write);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT HANDLE WINAPI CreateFileW(const unsigned short *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE template_file);

#define MARK 1234u
#define FILL 0xA5A5A5A5u

static INFORMATION info(const char *name, HANDLE file) {
    INFORMATION data;
    DWORD i, error, times[6], touched = 0;
    BOOL result;
    for (i = 0; i < sizeof data / 4; i++) {
        ((DWORD *)&data)[i] = FILL;
    }
    SetLastError(MARK);
    result = GetFileInformationByHandle(file, &data);
    error = GetLastError();
    put("info.");
    put(name);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    if (result) {
        put(" attributes=");
        put_hex(data.attributes);
        put(" size=");
        put_hex(data.size_high);
        put(":");
        put_hex(data.size_low);
        put(" links=");
        put_hex(data.links);
        GetFileTime(file, &times[0], &times[2], &times[4]);
        put(times[0] == data.creation[0] && times[1] == data.creation[1] && times[4] == data.write[0] && times[5] == data.write[1] ? " times=same" : " times=other");
    } else {
        for (i = 0; i < sizeof data / 4; i++) {
            touched |= (DWORD)(((DWORD *)&data)[i] != FILL) << i;
        }
        put(" touched=");
        put_hex(touched);
    }
    put("\r\n");
    return data;
}

static void move(const char *name, HANDLE file, LONGLONG distance, DWORD method, DWORD with_out) {
    LONGLONG position = 0x1122334455667788LL;
    DWORD error, read = 99;
    BOOL result;
    char byte = '-', shown[2] = {0, 0};
    SetLastError(MARK);
    result = SetFilePointerEx(file, distance, with_out ? &position : NULL, method);
    error = GetLastError();
    put("move.");
    put(name);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" position=");
    put_hex((DWORD)(position >> 32));
    put(":");
    put_hex((DWORD)position);
    ReadFile(file, &byte, 1, &read, NULL);
    put(" read=");
    put_hex(read);
    shown[0] = byte;
    put(" byte=");
    put(shown);
    put("\r\n");
}

void entry(void) {
    static const unsigned short NAME[] = {'f', 'i', 'l', 'e', 'i', 'n', 'f', 'o', '.', 't', 'm', 'p', 0};
    static const unsigned short DIRECTORY[] = {'f', 'i', 'l', 'e', 'i', 'n', 'f', 'o', '.', 'd', 'i', 'r', 0};
    HANDLE file, again, other, directory, event;
    INFORMATION first, second, third, fourth;
    DWORD written;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fileinfo: start\r\n");
    DeleteFileA("fileinfo.tmp");
    DeleteFileA("fileinfo.two");
    RemoveDirectoryA("fileinfo.dir");
    file = CreateFileA("fileinfo.tmp", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_NEW, 0x80, NULL);
    first = info("empty", file);
    WriteFile(file, "0123456789", 10, &written, NULL);
    first = info("written", file);
    SetLastError(MARK);
    again = CreateFileW(NAME, 0x120089u, 7, NULL, OPEN_EXISTING, 0, NULL);
    line("open.unity", again == INVALID_HANDLE_VALUE);
    line("open.unity.error", GetLastError());
    second = info("again", again);
    other = CreateFileA("fileinfo.two", GENERIC_READ | GENERIC_WRITE, 7, NULL, CREATE_NEW, 0x80, NULL);
    third = info("other", other);
    line("same.volume", first.volume == second.volume);
    line("same.volume.other", first.volume == third.volume);
    line("same.index", first.index_high == second.index_high && first.index_low == second.index_low);
    line("same.index.other", first.index_high == third.index_high && first.index_low == third.index_low);
    SetLastError(MARK);
    CreateDirectoryA("fileinfo.dir", NULL);
    directory = CreateFileW(DIRECTORY, GENERIC_READ, 7, NULL, OPEN_EXISTING, 0x02000000u, NULL);
    line("open.directory", directory == INVALID_HANDLE_VALUE);
    fourth = info("directory", directory);
    line("same.volume.directory", first.volume == fourth.volume);
    SetFileAttributesA("fileinfo.tmp", 1);
    info("readonly", again);
    SetFileAttributesA("fileinfo.tmp", 0x80);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    info("event", event);
    info("null", NULL);
    info("invalid", INVALID_HANDLE_VALUE);
    move("start", again, 0, 0, 0);
    move("begin3", again, 3, 0, 1);
    move("current2", again, 2, 1, 1);
    move("back1", again, -1, 1, 1);
    move("end", again, 0, 2, 1);
    move("end-2", again, -2, 2, 1);
    move("past", again, 100, 0, 1);
    move("past4g", again, 0x100000005LL, 0, 1);
    move("low0", again, 0x500000000LL, 0, 0);
    move("back.out", again, 0, 0, 1);
    move("negative", again, -1, 0, 1);
    move("negative.current", again, -100, 1, 1);
    move("negative.null", again, -100, 0, 0);
    move("huge", again, 0x7FFFFFFFFFFFFFFFLL, 0, 1);
    move("huge.current", again, 0x7FFFFFFFFFFFFFFFLL, 1, 1);
    move("method3", again, 0, 3, 1);
    move("event", event, 0, 0, 1);
    move("null", NULL, 0, 0, 1);
    CloseHandle(directory);
    CloseHandle(other);
    CloseHandle(again);
    CloseHandle(file);
    info("closed", file);
    DeleteFileA("fileinfo.tmp");
    DeleteFileA("fileinfo.two");
    RemoveDirectoryA("fileinfo.dir");
    put("fileinfo: exit\r\n");
    ExitProcess(42);
}
