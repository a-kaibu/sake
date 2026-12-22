/* D3DReadFileToBlob と D3DWriteBlobToFile の測定。 */
#include "d3dreflect.h"
typedef unsigned short WCHAR16;
IMPORT DWORD WINAPI D3DReadFileToBlob(const WCHAR16 *, void **);
IMPORT DWORD WINAPI D3DWriteBlobToFile(void *, const WCHAR16 *, DWORD);
IMPORT const char *WINAPI GetCommandLineA(void);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR16 *);
IMPORT BOOL WINAPI SetFileAttributesA(const char *, DWORD);
IMPORT DWORD WINAPI D3DCreateBlob(DWORD, void **);
#define KEPT ((void *)0xAAAAAAAA)
#define W(s) ((const WCHAR16 *)L##s)

static void place(const char *name, const char *data, DWORD size) {
    HANDLE file = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL); DWORD n;
    WriteFile(file, data, size, &n, NULL); CloseHandle(file);
}
static void read(const char *what, const WCHAR16 *name) {
    void *blob = KEPT; DWORD result, i, size;
    SetLastError(0x1234); result = D3DReadFileToBlob(name, &blob); size = GetLastError();
    say(what); hex(result); hex(size);
    if (result == 0) { const unsigned char *at = (const unsigned char *)CALL0(blob, 3); size = CALL0(blob, 4); say(" size"); hex(size); hex((DWORD)at & 7); for (i = 0; i < size && i < 8; i++) hex(at[i]); hex(CALL0(blob, 2)); }
    else { say(blob == KEPT ? " kept" : blob == NULL ? " null" : " other"); }
    say("\r\n"); flush();
}
static void write(const char *what, void *blob, const WCHAR16 *name, DWORD over) {
    DWORD result, error;
    SetLastError(0x1234); result = D3DWriteBlobToFile(blob, name, over); error = GetLastError();
    say(what); hex(over); hex(result); hex(error); if (name != NULL) { SetLastError(0); hex(GetFileAttributesW(name)); } say("\r\n"); flush();
}
void entry(void) {
    static const DWORD SHARES[] = {0, 1, 2, 3, 4, 7}, ACCESS[] = {0x80000000, 0x40000000, 0xC0000000, 0};
    void *blob, *none; DWORD i, k; char *at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    { const char *line = GetCommandLineA(); DWORD n = 0; while (line[n] != 0) n++; k = (DWORD)(line[n - 1] - '0'); }
    CreateDirectoryA("sub", NULL);
    place("empty.bin", "", 0); place("one.bin", "x", 1); place("ten.bin", "0123456789", 10); place("ro.bin", "ro", 2); SetFileAttributesA("ro.bin", 1);
    D3DCreateBlob(5, &blob);
    if (k == 1) { say("null blob"); flush(); SetLastError(0x1234); hex(D3DReadFileToBlob(W("ten.bin"), NULL)); hex(GetLastError()); say("\r\n"); flush(); ExitProcess(42); }
    if (k == 2) { say("null blob missing"); flush(); SetLastError(0x1234); hex(D3DReadFileToBlob(W("missing.bin"), NULL)); hex(GetLastError()); say("\r\n"); flush(); ExitProcess(42); }
    if (k == 3) { say("w null name"); flush(); write("", blob, NULL, 0); ExitProcess(42); }
    if (k == 4) { say("w null blob"); flush(); write("", NULL, W("nul1.bin"), 0); ExitProcess(42); }
    if (k == 5) { say("w null both"); flush(); write("", NULL, NULL, 1); ExitProcess(42); }
    read("missing", W("missing.bin")); read("missing dir", W("nodir\\a.bin")); read("dir", W("sub")); read("empty", W("empty.bin")); read("one", W("one.bin")); read("ten", W("ten.bin")); read("ro", W("ro.bin"));
    read("empty name", W("")); read("star", W("*.bin")); read("null", NULL);
    for (i = 0; i < 6; i++) for (k = 0; k < 4; k++) {
        HANDLE file = CreateFileA("ten.bin", ACCESS[k], SHARES[i], NULL, 3, 0, NULL);
        hex(SHARES[i]); hex(ACCESS[k]); read(" held read", W("ten.bin")); CloseHandle(file);
    }
    D3DCreateBlob(5, &blob); at = (char *)CALL0(blob, 3); for (i = 0; i < 5; i++) at[i] = (char)('a' + i);
    D3DCreateBlob(0, &none);
    write("new", blob, W("new.bin"), 0); read(" new", W("new.bin"));
    write("again", blob, W("new.bin"), 0); write("again", blob, W("new.bin"), 1); write("again", blob, W("new.bin"), 2);
    write("shorter", blob, W("ten.bin"), 1); read(" ten", W("ten.bin")); write("fresh", blob, W("fresh.bin"), 1);
    write("ro", blob, W("ro.bin"), 0); write("ro", blob, W("ro.bin"), 1); write("dir", blob, W("sub"), 0); write("dir", blob, W("sub"), 1); write("nodir", blob, W("nodir\\a.bin"), 0);
    write("none", none, W("zero.bin"), 0); read(" zero", W("zero.bin")); write("empty name", blob, W(""), 0); 
    for (i = 0; i < 6; i++) for (k = 0; k < 4; k++) {
        HANDLE file = CreateFileA("new.bin", ACCESS[k], SHARES[i], NULL, 3, 0, NULL);
        hex(SHARES[i]); hex(ACCESS[k]); write(" held write", blob, W("new.bin"), 1); CloseHandle(file);
    }
    say("blob"); hex(CALL0(blob, 2)); say("\r\n"); flush();
    SetFileAttributesA("ro.bin", 0x80);
    ExitProcess(42);
}
