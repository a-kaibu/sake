/* IWICStream::Stat のファイルの上の流れの時刻。SetFileTime で決めた時刻を、流れと一部の流れの Stat と GetFileTime で読む。 */
#include "wicfile.h"

IMPORT void *WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
typedef BOOL(WINAPI *set_time)(HANDLE, const void *, const void *, const void *);
typedef BOOL(WINAPI *get_time)(HANDLE, void *, void *, void *);

static const unsigned short name[] = {'w', 'i', 'c', 's', 't', 't', 'i', 'm', 'e', '.', 't', 'm', 'p', 0};

static void whole(const char *label, void *in, DWORD flag) {
    DWORD info[18], i;
    fill(info, 0xcc, sizeof info);
    put(label);
    line("  flag", flag);
    SetLastError(MARK);
    show("  stat", CALL2(in, STREAM_STAT, info, flag));
    line("  name", placed((void *)info[0]));
    for (i = 1; i < 18; i++) {
        line("  word", info[i]);
    }
}

void entry(void) {
    void *in = NULL, *part = NULL;
    DWORD done, times[6] = {0x11111111, 0x01d00001, 0x22222222, 0x01d00002, 0x33333333, 0x01d00003}, got[6], i;
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    file = CreateFileA("wicsttime.tmp", 0x40000000u, 0, NULL, 2, 0, NULL);
    WriteFile(file, "abcdefghijkl", 12, &done, NULL);
    line("set", ((set_time)GetProcAddress(GetModuleHandleA("kernel32.dll"), "SetFileTime"))(file, (void *)&times[0], (void *)&times[2], (void *)&times[4]));
    CloseHandle(file);
    CALL1(wic, NEW_STREAM, &in);
    show("open", CALL2(in, STREAM_FROM_FILE, name, 0x80000000u));
    whole("file", in, 0);
    whole("file", in, 1);
    whole("file", in, 7);
    CALL1(wic, NEW_STREAM, &part);
    show("region", CALL5(part, STREAM_FROM_REGION, in, 2, 0, 3, 0));
    whole("part", part, 1);
    RELEASE(part);
    RELEASE(in);
    file = CreateFileA("wicsttime.tmp", 0x80000000u, 1, NULL, 3, 0, NULL);
    line("get", ((get_time)GetProcAddress(GetModuleHandleA("kernel32.dll"), "GetFileTime"))(file, (void *)&got[0], (void *)&got[2], (void *)&got[4]));
    for (i = 0; i < 6; i++) {
        line("  time", got[i]);
    }
    CloseHandle(file);
    DeleteFileA("wicsttime.tmp");
    ExitProcess(42);
}
