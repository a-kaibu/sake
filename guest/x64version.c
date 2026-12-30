/*
 * x64 の version の全ての関数。VerQueryValueA・W は値の番地を 8 バイトで書く。資源は guest/x64version.rc (guest/verinfow.rc と同じ)。
 *
 * - size<A|W>: GetFileVersionInfoSize の大きさと、ハンドルの出力 (前に 0x5A5A5A5A)。
 * - info<A|W>: 大きさの入れ物への GetFileVersionInfo の答えと資源の長さ。
 * - <名前><A|W>: VerQueryValue の答え、長さ、値の位置 (入れ物の先頭から)、値の先頭の 4 バイト。無い名前は値の変数が前のまま。
 * - lang<A|W>: VerLanguageName の答えの長さと名前。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(const char *name, DWORD *handle);
IMPORT DWORD WINAPI GetFileVersionInfoSizeW(const WCHAR *name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(const char *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI GetFileVersionInfoW(const WCHAR *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI VerQueryValueA(const void *block, const char *sub, void **value, UINT *len);
IMPORT BOOL WINAPI VerQueryValueW(const void *block, const WCHAR *sub, void **value, UINT *len);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

typedef DWORD(WINAPI *NarrowName)(DWORD id, char *name, DWORD size);
typedef DWORD(WINAPI *WideName)(DWORD id, WCHAR *name, DWORD size);

#define SIZE 4096
#define UNTOUCHED ((void *)0x5A5A5A5A5A5A5A5Aull)

static unsigned char ansi_block[SIZE];
static unsigned char wide_block[SIZE];
static WCHAR units[260];
static WCHAR sub_units[64];

static const char *const NAMES[] = {
    "\\", "\\VarFileInfo\\Translation", "\\StringFileInfo\\041104b0\\FileVersion", "\\StringFileInfo\\041104B0\\productname",
    "\\StringFileInfo\\041104b0\\Nope",
};

static const WCHAR *widen(const char *text, WCHAR *to) {
    DWORD i = 0;
    do {
        to[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
    return to;
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void queried(DWORD number, const char *form, const unsigned char *block, BOOL ok, const void *value, UINT len) {
    field("query", number);
    put(form);
    field(".ok=", (DWORD)ok);
    field(" len=", len);
    if (ok) {
        const unsigned char *bytes = (const unsigned char *)value;
        field(" at=", (DWORD)(bytes - block));
        field(" head=", (DWORD)bytes[0] | (DWORD)bytes[1] << 8 | (DWORD)bytes[2] << 16 | (DWORD)bytes[3] << 24);
    } else {
        field(" untouched=", value == UNTOUCHED);
    }
    put("\r\n");
}

void entry(void) {
    char path[260];
    char name[64];
    DWORD i, size, handle, got;
    void *value;
    UINT len;
    BOOL ok;
    HANDLE version;
    NarrowName narrow_name;
    WideName wide_name;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64version: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    widen(path, units);
    handle = 0x5A5A5A5A;
    size = GetFileVersionInfoSizeA(path, &handle);
    field("sizeA=", size);
    field(" handle=", handle);
    handle = 0x5A5A5A5A;
    field(" sizeW=", GetFileVersionInfoSizeW(units, &handle));
    field(" handle=", handle);
    put("\r\n");
    field("infoA=", (DWORD)GetFileVersionInfoA(path, 0, size, ansi_block));
    field(" len=", (DWORD)ansi_block[0] | (DWORD)ansi_block[1] << 8);
    field(" infoW=", (DWORD)GetFileVersionInfoW(units, 0, size, wide_block));
    field(" len=", (DWORD)wide_block[0] | (DWORD)wide_block[1] << 8);
    put("\r\n");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        value = UNTOUCHED;
        len = 0x5A5A5A5A;
        ok = VerQueryValueA(ansi_block, NAMES[i], &value, &len);
        queried(i, "A", ansi_block, ok, value, len);
        value = UNTOUCHED;
        len = 0x5A5A5A5A;
        ok = VerQueryValueW(wide_block, widen(NAMES[i], sub_units), &value, &len);
        queried(i, "W", wide_block, ok, value, len);
    }
    /* kernel32 にも同じ名前の関数があるので、version の関数は名前で引く。 */
    version = LoadLibraryA("version.dll");
    narrow_name = (NarrowName)GetProcAddress(version, "VerLanguageNameA");
    wide_name = (WideName)GetProcAddress(version, "VerLanguageNameW");
    got = narrow_name(0x0409, name, sizeof name);
    field("langA=", got);
    put(" ");
    put(name);
    put("\r\n");
    got = wide_name(0x0411, units, 260);
    field("langW=", got);
    put(" ");
    for (i = 0; units[i] != 0 && i < 63; i++) {
        name[i] = units[i] < 0x80 ? (char)units[i] : '?';
    }
    name[i] = 0;
    put(name);
    put("\r\n");
    put("x64version: exit\r\n");
    ExitProcess(42);
}
