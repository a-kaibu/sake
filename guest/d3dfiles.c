/*
 * D3DReadFileToBlob と D3DWriteBlobToFile: 無い・空・読み取り専用のファイル、ディレクトリ、おかしな名前、開いたままのファイルの共有、
 * 上書きの指定。答え・最後のエラー・出力先・中身を書く。
 */
#include "d3dreflect.h"

typedef unsigned short WIDE;
IMPORT HANDLE WINAPI CreateFileW(const WIDE *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE template);
IMPORT BOOL WINAPI SetFileAttributesA(const char *name, DWORD attributes);
IMPORT DWORD WINAPI D3DCreateBlob(DWORD size, void **blob);
IMPORT DWORD WINAPI D3DReadFileToBlob(const WIDE *name, void **blob);
IMPORT DWORD WINAPI D3DWriteBlobToFile(void *blob, const WIDE *name, DWORD overwrite);

#define SOME(list) (sizeof list / sizeof list[0])
#define KEPT ((void *)0xAAAAAAAAu)
#define W(text) ((const WIDE *)L##text)

static const DWORD SHARES[] = {0, 1, 2, 3, 4, 7};
static const DWORD ACCESS[] = {0x80000000, 0x40000000, 0xC0000000};

static void place(const char *name, const char *data, DWORD size) {
    HANDLE file = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written = 0;
    WriteFile(file, data, size, &written, NULL);
    CloseHandle(file);
}

static void read(const char *what, const WIDE *name) {
    void *blob = KEPT;
    DWORD result, error, size, i;
    SetLastError(0x1234);
    result = D3DReadFileToBlob(name, &blob);
    error = GetLastError();
    say(what);
    hex(result);
    hex(error);
    if (result == 0) {
        const unsigned char *at = (const unsigned char *)CALL0(blob, 3);
        size = CALL0(blob, 4);
        say(" size");
        hex(size);
        for (i = 0; i < size; i++) {
            hex(at[i]);
        }
        hex(CALL0(blob, 2));
    } else {
        say(blob == KEPT ? " kept" : blob == NULL ? " null" : " other");
    }
    say("\r\n");
}

static void write(const char *what, void *blob, const WIDE *name, DWORD overwrite) {
    DWORD result, error;
    SetLastError(0x1234);
    result = D3DWriteBlobToFile(blob, name, overwrite);
    error = GetLastError();
    say(what);
    hex(overwrite);
    hex(result);
    hex(error);
    say("\r\n");
}

void entry(void) {
    static const char *const COLONS[] = {
        "d3dsub\\C:\\x", "C:\\C:\\x", "nodir\\C:\\x", "C:\\nodir\\C:\\x\\y", "d3dsub\\a:b\\x", "d3dsub\\:\\x", "d3dsub\\a:\\x", "d3dsub\\C:\\*", "d3dsub\\C:\\",
    };
    void *blob = NULL, *none = NULL;
    char *at;
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA("d3dsub", NULL);
    place("empty.bin", "", 0);
    place("ten.bin", "0123456789", 10);
    place("ro.bin", "ro", 2);
    SetFileAttributesA("ro.bin", 1);
    read("missing", W("missing.bin"));
    read("missing dir", W("nodir\\a.bin"));
    read("dir", W("d3dsub"));
    read("empty", W("empty.bin"));
    read("ten", W("ten.bin"));
    read("ro", W("ro.bin"));
    read("empty name", W(""));
    read("star", W("*.bin"));
    read("null", NULL);
    read("space", W("ten.bin "));
    read("dot", W("ten.bin."));
    read("spaces and dots", W("ten.bin . ."));
    for (i = 0; i < SOME(SHARES); i++) {
        for (k = 0; k < SOME(ACCESS); k++) {
            HANDLE file = CreateFileA("ten.bin", ACCESS[k], SHARES[i], NULL, 3, 0, NULL);
            hex(SHARES[i]);
            hex(ACCESS[k]);
            read(" held read", W("ten.bin"));
            CloseHandle(file);
        }
    }
    D3DCreateBlob(5, &blob);
    at = (char *)CALL0(blob, 3);
    for (i = 0; i < 5; i++) {
        at[i] = (char)('a' + i);
    }
    D3DCreateBlob(0, &none);
    write("new", blob, W("new.bin"), 0);
    read("new", W("new.bin"));
    write("again", blob, W("new.bin"), 0);
    write("again", blob, W("new.bin"), 1);
    write("again", blob, W("new.bin"), 2);
    write("shorter", blob, W("ten.bin"), 1);
    read("ten", W("ten.bin"));
    write("fresh", blob, W("fresh.bin"), 1);
    write("ro", blob, W("ro.bin"), 0);
    write("ro", blob, W("ro.bin"), 1);
    write("dir", blob, W("d3dsub"), 0);
    write("dir", blob, W("d3dsub"), 1);
    write("nodir", blob, W("nodir\\a.bin"), 0);
    write("none", none, W("zero.bin"), 0);
    read("zero", W("zero.bin"));
    write("empty name", blob, W(""), 0);
    write("trailing", blob, W("fresh.bin. "), 0);
    write("trailing", blob, W("trail.bin. "), 0);
    read("trailing", W("trail.bin"));
    write("null name", blob, NULL, 0);
    write("null both", NULL, NULL, 1);
    for (i = 0; i < SOME(SHARES); i++) {
        for (k = 0; k < SOME(ACCESS); k++) {
            HANDLE file = CreateFileA("new.bin", ACCESS[k], SHARES[i], NULL, 3, 0, NULL);
            hex(SHARES[i]);
            hex(ACCESS[k]);
            write(" held write", blob, W("new.bin"), 1);
            CloseHandle(file);
        }
    }
    /* 名前の無い CreateFile。 */
    SetLastError(0x1234);
    say("create null");
    hex((DWORD)CreateFileW(NULL, 0x80000000, 1, NULL, 3, 0x80, NULL));
    hex(GetLastError());
    SetLastError(0x1234);
    hex((DWORD)CreateFileA(NULL, 0x80000000, 1, NULL, 3, 0x80, NULL));
    hex(GetLastError());
    SetLastError(0x1234);
    hex((DWORD)CreateFileW(NULL, 0x40000000, 0, NULL, 1, 0x80, NULL));
    hex(GetLastError());
    say("\r\n");
    /* 途中の部分にコロンのある名前。 */
    for (i = 0; i < SOME(COLONS); i++) {
        for (k = 0; k < 2; k++) {
            HANDLE file;
            SetLastError(0x1234);
            file = CreateFileA(COLONS[i], k == 0 ? 0x80000000 : 0x40000000, 1, NULL, k == 0 ? 3 : 2, 0x80, NULL);
            say(COLONS[i]);
            hex(file == INVALID_HANDLE_VALUE);
            hex(GetLastError());
            say("\r\n");
        }
    }
    say("blobs");
    hex(CALL0(blob, 2));
    hex(CALL0(none, 2));
    say("\r\n");
    flush();
    SetFileAttributesA("ro.bin", 0x80);
    DeleteFileA("ro.bin");
    DeleteFileA("empty.bin");
    DeleteFileA("ten.bin");
    DeleteFileA("new.bin");
    DeleteFileA("fresh.bin");
    DeleteFileA("zero.bin");
    DeleteFileA("trail.bin");
    RemoveDirectoryA("d3dsub");
    ExitProcess(42);
}
