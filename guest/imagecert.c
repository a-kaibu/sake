/*
 * imagehlp の証明書の表の関数を測る: 見出し・中身・列挙・追加・削除・要約の流れ。像は実行時に組み立てて、ファイルに書く。
 * imagehlp はリンカの版が 3 より小さく小版が 5 より小さい像を受けないので、版 14 にする。
 * 呼んだ後のファイルは大きさと全体の要約、検査和の欄、ディレクトリの欄で出す。
 */
#include "imagecert.h"

static void reading(HANDLE file) {
    for (DWORD i = 0; i < 4; i++) {
        header(file, i);
    }
    data(file, 0, 0, 1);
    data(file, 0, 0, 0);
    data(file, 0, 12, 0);
    data(file, 0, 13, 0);
    data(file, 1, 128, 0);
    data(file, 3, 128, 0);
    enumerate(file, 0xff, 0, 0);
    enumerate(file, 0xff, 8, 1);
    enumerate(file, 0xff, 1, 1);
    enumerate(file, 0xff, 0, 1);
    enumerate(file, 2, 8, 1);
    enumerate(file, 1, 8, 1);
    enumerate(file, 0, 8, 1);
    enumerate(file, 0xffff, 8, 1);
}

static HANDLE made(SHAPE shape, DWORD access) {
    build(shape);
    store(NAME, image_size);
    HANDLE file = open_with(access);
    SetFilePointer(file, 7, NULL, 0);
    return file;
}

/* 表を手で置く: 各項目は dwLength と型。`extra` は表の大きさに足すバイト。 */
static void table_of(const DWORD *lengths, int extra, DWORD shift, DWORD trailing) {
    SHAPE none = {0, 16, 0, 0};
    build(none);
    DWORD start = 0x800 + shift;
    DWORD end = start;
    for (int i = 0; i < 2; i++) {
        DWORD length = lengths[i];
        word(image + end, length);
        half(image + end + 4, 0x200);
        half(image + end + 6, 2);
        int plain = length > 8 && length < 0x100;
        fill(image + end + 8, plain ? length - 8 : 0, (unsigned char)(0x10 * (i + 1)));
        end += ((plain ? length : 8) + 7) & ~7u;
    }
    end += (DWORD)extra;
    word(image + 0x98 + 96 + 32, start);
    word(image + 0x98 + 96 + 36, end - start);
    fill(image + end, trailing, 0x77);
    image_size = end + trailing;
}

static void looks(HANDLE file) {
    enumerate(file, 0xff, 8, 1);
    for (DWORD i = 0; i < 3; i++) {
        header(file, i);
    }
    data(file, 0, 128, 0);
    data(file, 1, 128, 0);
}

static void walk(const char *name, DWORD first, DWORD second, int extra, DWORD shift, DWORD trailing, int changes) {
    DWORD lengths[2] = {first, second};
    put(name);
    put("\r\n");
    table_of(lengths, extra, shift, trailing);
    store(NAME, image_size);
    HANDLE file = open_with(GENERIC_READ | GENERIC_WRITE);
    looks(file);
    if (changes) {
        adding(file, 12, 0x200, 2);
        removing(file, 0);
    }
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SHAPE three = {3, 16, 0, 0};
    put("three\r\n");
    HANDLE file = made(three, GENERIC_READ);
    reading(file);
    enumerate(file, 3, 8, 1);
    enumerate(file, 4, 8, 1);
    enumerate(file, 0xfe, 8, 1);
    enumerate(file, 0x100, 8, 1);
    file_state(file);
    put("read-only\r\n");
    removing(file, 7);
    adding(file, 16, 0x200, 2);
    removing(file, 0);
    CloseHandle(file);

    put("write-only\r\n");
    file = made(three, GENERIC_WRITE);
    header(file, 0);
    enumerate(file, 0xff, 8, 1);
    adding(file, 12, 0x200, 2);
    CloseHandle(file);

    put("add and remove\r\n");
    file = made(three, GENERIC_READ | GENERIC_WRITE);
    adding(file, 17, 0x200, 2);
    adding(file, 8, 0x100, 9);
    adding(file, 7, 0x200, 2);
    adding(file, 0, 0x200, 2);
    removing(file, 0);
    removing(file, 9);
    removing(file, 3);
    removing(file, 0);
    removing(file, 0);
    removing(file, 0);
    removing(file, 0);
    CloseHandle(file);

    put("all removed\r\n");
    file = made(three, GENERIC_READ | GENERIC_WRITE);
    removing(file, 2);
    removing(file, 1);
    removing(file, 0);
    enumerate(file, 0xff, 8, 1);
    adding(file, 9, 0x200, 2);
    CloseHandle(file);

    put("no table, odd overlay\r\n");
    SHAPE bare = {0, 16, 0, 5};
    file = made(bare, GENERIC_READ | GENERIC_WRITE);
    header(file, 0);
    enumerate(file, 0xff, 8, 1);
    data(file, 0, 128, 0);
    removing(file, 0);
    adding(file, 13, 0x200, 2);
    removing(file, 0);
    CloseHandle(file);

    put("overlay before table\r\n");
    SHAPE over = {2, 16, 0, 24};
    file = made(over, GENERIC_READ | GENERIC_WRITE);
    removing(file, 1);
    removing(file, 0);
    adding(file, 9, 0x200, 2);
    CloseHandle(file);

    walk("length four", 4, 12, 0, 0, 0, 1);
    walk("length seven", 7, 12, 0, 0, 0, 1);
    walk("length eight", 8, 12, 0, 0, 0, 1);
    walk("zero length", 0, 12, 0, 0, 0, 0);
    walk("second too long", 12, 0x1000, 0, 0, 0, 0);
    walk("first too long", 0x1000, 12, 0, 0, 0, 0);
    walk("zeros after", 12, 16, 16, 0, 0, 0);
    walk("size cut", 12, 16, -4, 0, 0, 0);
    walk("unaligned", 12, 16, 0, 4, 0, 0);
    walk("trailing data", 12, 16, 0, 0, 40, 0);
    walk("last short", 12, 7, 0, 0, 0, 0);

    static const unsigned char majors[6] = {2, 2, 2, 2, 3, 0};
    static const unsigned char minors[6] = {0, 4, 5, 200, 0, 9};
    for (int version = 0; version < 6; version++) {
        build(three);
        image[0x98 + 2] = majors[version];
        image[0x98 + 3] = minors[version];
        store(NAME, image_size);
        file = open_with(GENERIC_READ);
        line("version", (DWORD)majors[version] * 256 + minors[version]);
        enumerate(file, 0xff, 8, 1);
        CloseHandle(file);
    }
    static const char *variants[9] = {"no MZ", "no PE", "short optional header", "other machine", "far header",
                                      "odd header", "PE32+", "ROM magic", "not an image"};
    for (int v = 0; v < 9; v++) {
        put(variants[v]);
        put("\r\n");
        build(three);
        if (v == 0) image[1] = 'X';
        if (v == 1) image[0x81] = 'X';
        if (v == 2) half(image + 0x94, 96);
        if (v == 3) half(image + 0x84, 0x1234);
        if (v == 4) word(image + 0x3c, 0x10000);
        if (v == 5) word(image + 0x3c, 0x81);
        if (v == 6) {
            half(image + 0x98, 0x20b);
            half(image + 0x94, 240);
        }
        if (v == 7) half(image + 0x98, 0x107);
        if (v == 8) image[0] = 'X';
        store(NAME, image_size);
        file = open_with(GENERIC_READ | GENERIC_WRITE);
        header(file, 0);
        enumerate(file, 0xff, 8, 1);
        adding(file, 16, 0x200, 2);
        CloseHandle(file);
    }
    for (int dirs = 4; dirs <= 5; dirs++) {
        SHAPE few = {2, 16, 0, 0};
        few.directories = dirs;
        line("directories", (DWORD)dirs);
        file = made(few, GENERIC_READ | GENERIC_WRITE);
        looks(file);
        adding(file, 12, 0x200, 2);
        looks(file);
        CloseHandle(file);
    }
    put("empty\r\n");
    store(NAME, 0);
    file = open_with(GENERIC_READ);
    header(file, 0);
    enumerate(file, 0xff, 8, 1);
    CloseHandle(file);
    put("cut table\r\n");
    build(three);
    store(NAME, image_size - 20);
    file = open_with(GENERIC_READ);
    header(file, 0);
    header(file, 2);
    enumerate(file, 0xff, 8, 1);
    CloseHandle(file);

    put("bad handles\r\n");
    header((HANDLE)0, 0);
    header((HANDLE)0x4321, 0);
    header(INVALID_HANDLE_VALUE, 0);
    enumerate((HANDLE)0x4321, 0xff, 8, 1);
    removing((HANDLE)0x4321, 0);
    put("null pointers\r\n");
    file = made(three, GENERIC_READ | GENERIC_WRITE);
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageGetCertificateHeader(file, 0, NULL);
    line("header", (DWORD)ok);
    line("  error", GetLastError());
    SetLastError(0x5a5a5a5a);
    ok = ImageGetCertificateData(file, 0, NULL, NULL);
    line("data", (DWORD)ok);
    line("  error", GetLastError());
    SetLastError(0x5a5a5a5a);
    ok = ImageEnumerateCertificates(file, 0xff, NULL, NULL, 0);
    line("enumerate", (DWORD)ok);
    line("  error", GetLastError());
    SetLastError(0x5a5a5a5a);
    ok = ImageAddCertificate(file, NULL, NULL);
    line("add", (DWORD)ok);
    line("  error", GetLastError());
    SetLastError(0x5a5a5a5a);
    DWORD index = 0x77;
    added.length = 12;
    ok = ImageAddCertificate(file, &added, NULL);
    line("add without index", (DWORD)ok);
    line("  error", GetLastError());
    line("  index", index);
    file_state(file);
    CloseHandle(file);
    DeleteFileA(NAME);
    ExitProcess(42);
}
