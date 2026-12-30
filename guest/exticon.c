/*
 * アイコンの組の無い実行ファイル自身、実行ファイルでないファイル、アイコンのファイルからの ExtractIconA (shell32)。番号 0・1・-1 で、
 * 戻り値の種類、最後のエラー、取り出したアイコンの大きさと点を出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    BOOL icon;
    DWORD x, y;
    HANDLE mask, color;
} ICONINFO;

typedef struct {
    LONG type, width, height, stride;
    unsigned short planes, bits;
    void *data;
} BITMAP;

IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, DWORD index);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONINFO *info);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *into);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *into, DWORD size);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);

#define MARK 1234u

/* 1 個の 16x16・32 ビットの像を持つアイコンのファイル。 */
#define SIDE 16
#define XOR_BYTES (SIDE * SIDE * 4)
#define AND_BYTES (SIDE * 4)
#define IMAGE_BYTES (40 + XOR_BYTES + AND_BYTES)

static unsigned char icon_file[6 + 16 + IMAGE_BYTES];
static unsigned char two_file[6 + 32 + 2 * IMAGE_BYTES];

static void put16(unsigned char *at, DWORD value) {
    at[0] = (unsigned char)value;
    at[1] = (unsigned char)(value >> 8);
}

static void put32(unsigned char *at, DWORD value) {
    put16(at, value);
    put16(at + 2, value >> 16);
}

static void build(unsigned char *file, DWORD count) {
    DWORD i, p;
    put16(file + 2, 1);
    put16(file + 4, count);
    for (i = 0; i < count; i++) {
        unsigned char *entry = file + 6 + 16 * i;
        DWORD offset = 6 + 16 * count + IMAGE_BYTES * i;
        unsigned char *image = file + offset;
        entry[0] = SIDE;
        entry[1] = SIDE;
        put16(entry + 4, 1);
        put16(entry + 6, 32);
        put32(entry + 8, IMAGE_BYTES);
        put32(entry + 12, offset);
        put32(image, 40);
        put32(image + 4, SIDE);
        put32(image + 8, 2 * SIDE);
        put16(image + 12, 1);
        put16(image + 14, 32);
        for (p = 0; p < SIDE * SIDE; p++)
            put32(image + 40 + 4 * p, 0xff000000u | (i ? 0x00ff00u : 0x0000ffu));
    }
}

static void write_file(const char *path, const void *bytes, DWORD size) {
    DWORD written = 0;
    HANDLE file = CreateFileA(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, bytes, size, &written, NULL);
    CloseHandle(file);
}

static void describe(HANDLE icon) {
    ICONINFO info;
    BITMAP color, mask;
    if (!GetIconInfo(icon, &info)) {
        put(" no info\r\n");
        return;
    }
    GetObjectA(info.color, sizeof color, &color);
    GetObjectA(info.mask, sizeof mask, &mask);
    line(" width", (DWORD)color.width);
    line(" height", (DWORD)color.height);
    line(" bits", color.bits);
    line(" mask.height", (DWORD)mask.height);
    DeleteObject(info.color);
    DeleteObject(info.mask);
}

static void ask(const char *name, const char *path) {
    static const DWORD indexes[] = {0, 1, 0xffffffffu};
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < 3; i++) {
        SetLastError(MARK);
        HANDLE icon = ExtractIconA(NULL, path, indexes[i]);
        DWORD error = GetLastError();
        put(" index=");
        put_hex(indexes[i]);
        put(" error=");
        put_hex(error);
        if ((__UINTPTR_TYPE__)icon > 0xffff && indexes[i] != 0xffffffffu) {
            put(" icon\r\n");
            describe(icon);
            line(" destroy", (DWORD)DestroyIcon(icon));
        } else {
            line(" value", (DWORD)(__UINTPTR_TYPE__)icon);
        }
    }
}

void entry(void) {
    static char self[260];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("exticon: start\r\n");
    GetModuleFileNameA(NULL, self, sizeof self);
    ask("self", self);
    write_file("plain.txt", "plain text\r\n", 12);
    ask("text", "plain.txt");
    write_file("empty.dat", "", 0);
    ask("empty", "empty.dat");
    write_file("mz.exe", "MZ", 2);
    ask("short exe", "mz.exe");
    build(icon_file, 1);
    write_file("one.ico", icon_file, sizeof icon_file);
    ask("ico", "one.ico");
    write_file("named.txt", icon_file, sizeof icon_file);
    ask("ico named txt", "named.txt");
    build(two_file, 2);
    write_file("two.ico", two_file, sizeof two_file);
    ask("two", "two.ico");
    ask("directory", ".");
    put("exticon: end\r\n");
    ExitProcess(42);
}
