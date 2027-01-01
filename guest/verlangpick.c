/*
 * 版の情報の言語の選び方と、読めないファイルの版の情報の問い合わせの縦断シナリオ (version.dll)。資源は guest/verlangpick.rc の、
 * 英語 (FILEVERSION 1.2.3.4) と日本語 (2.2.3.4) の二つの版の情報。
 *
 * 自分の写しの資源の言語の番号の組を書き換えて (番号の小さい順に、1.x の版と 2.x の版)、GetFileVersionInfoSizeA の答えと最後の
 * エラー、読んだ版の情報の FILEVERSION の上位の語を書く。番号を書き換えない自分の実行ファイルも問う。続けて、無いディレクトリの中、
 * ディレクトリ、終わりが `\` の名前、使えない字の名前、空の名前、他の開き手が共有を許さないファイル、読むだけを許すファイルを問う。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(const char *name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(const char *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI VerQueryValueA(const void *block, const char *sub, void **value, DWORD *size);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);

#define MARK 1234u
#define MOST 65536u

static unsigned char image[MOST];
static unsigned char block[4096];
static DWORD got;

static DWORD word_at(const unsigned char *p) {
    return (DWORD)p[0] | (DWORD)p[1] << 8;
}

static DWORD dword_at(const unsigned char *p) {
    return word_at(p) | word_at(p + 2) << 16;
}

static void save(const char *name) {
    DWORD wrote = 0;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(file, image, got, &wrote, NULL);
    CloseHandle(file);
}

/* 資源の節の、ファイルの中の先頭。 */
static DWORD resources(void) {
    DWORD header = dword_at(image + 60);
    DWORD optional = header + 24;
    DWORD table = optional + (word_at(image + optional) == 0x20B ? 112 : 96);
    DWORD rva = dword_at(image + table + 16);
    DWORD section = optional + word_at(image + header + 20);
    DWORD count = word_at(image + header + 6);
    DWORD i;
    for (i = 0; i < count; i++, section += 40) {
        DWORD start = dword_at(image + section + 12);
        if (rva >= start && rva < start + dword_at(image + section + 8)) {
            return dword_at(image + section + 20) + rva - start;
        }
    }
    return 0;
}

/* 版の情報 (種類 16) の言語の二つの項目の番号を first と second にする。 */
static void patch(DWORD first, DWORD second) {
    DWORD base = resources();
    DWORD directory = base;
    DWORD entry = directory + 16;
    DWORD names, languages;
    while (dword_at(image + entry) != 16) {
        entry += 8;
    }
    names = base + (dword_at(image + entry + 4) & 0x7FFFFFFFu);
    languages = base + (dword_at(image + names + 20) & 0x7FFFFFFFu);
    image[languages + 16] = (unsigned char)first;
    image[languages + 17] = (unsigned char)(first >> 8);
    image[languages + 24] = (unsigned char)second;
    image[languages + 25] = (unsigned char)(second >> 8);
}

/* 版の情報の種類の番号を type に、名前の番号を name にする。 */
static void rename(DWORD type, DWORD name) {
    DWORD base = resources();
    DWORD entry = base + 16;
    DWORD names;
    while (dword_at(image + entry) != 16) {
        entry += 8;
    }
    names = base + (dword_at(image + entry + 4) & 0x7FFFFFFFu);
    image[entry] = (unsigned char)type;
    image[names + 16] = (unsigned char)name;
}

static void ask(const char *label, const char *name) {
    DWORD handle = 0x5A5A5A5Au;
    DWORD size, error;
    unsigned char *fixed = NULL;
    DWORD length = 0;
    BOOL ok;
    SetLastError(MARK);
    size = GetFileVersionInfoSizeA(name, &handle);
    error = GetLastError();
    put(label);
    put(".size=");
    put_hex(size);
    put(" error=");
    put_hex(error);
    put(" handle=");
    put_hex(handle);
    put("\r\n");
    SetLastError(MARK);
    ok = GetFileVersionInfoA(name, 0, size == 0 ? 600 : size, block);
    error = GetLastError();
    put(label);
    put(".info=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    if (ok && VerQueryValueA(block, "\\", (void **)&fixed, &length)) {
        put(" version=");
        put_hex(word_at(fixed + 10));
    }
    put("\r\n");
}

static void pair(const char *label, DWORD first, DWORD second) {
    patch(first, second);
    save("pick.tmp");
    ask(label, "pick.tmp");
    DeleteFileA("pick.tmp");
}

void entry(void) {
    char path[260];
    HANDLE file, held;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verlangpick: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, image, MOST, &got, NULL);
    CloseHandle(file);
    ask("own", path);
    SetCurrentDirectoryA("C:\\");
    CreateDirectoryA("sake-verpick", NULL);
    SetCurrentDirectoryA("C:\\sake-verpick");
    pair("en_ja", 0x409, 0x411);
    pair("de_ja", 0x407, 0x411);
    pair("de_fr", 0x407, 0x40C);
    pair("fr_ja", 0x40C, 0x411);
    pair("neutral_de", 0x000, 0x407);
    pair("neutral_en", 0x000, 0x409);
    pair("de_gb", 0x407, 0x809);
    pair("gb_au", 0x809, 0xC09);
    pair("de_user", 0x400, 0x407);
    pair("de_system", 0x407, 0x800);
    pair("english_de", 0x009, 0x407);
    pair("german_english", 0x007, 0x009);
    patch(0x409, 0x411);
    rename(15, 1);
    save("pick.tmp");
    ask("no_type", "pick.tmp");
    DeleteFileA("pick.tmp");
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, image, MOST, &got, NULL);
    CloseHandle(file);
    patch(0x409, 0x411);
    rename(16, 2);
    save("pick.tmp");
    ask("other_name", "pick.tmp");
    DeleteFileA("pick.tmp");
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, image, MOST, &got, NULL);
    CloseHandle(file);
    ask("nodir", "C:\\sake-verpick\\none\\a.dll");
    ask("directory", "C:\\sake-verpick");
    ask("trailing", "C:\\sake-verpick\\");
    ask("invalid", "C:\\sake-verpick\\a<b.dll");
    ask("empty", "");
    ask("missing", "C:\\sake-verpick\\a.dll");
    patch(0x409, 0x411);
    save("held.dll");
    held = CreateFileA("held.dll", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    ask("unshared", "C:\\sake-verpick\\held.dll");
    CloseHandle(held);
    held = CreateFileA("held.dll", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ask("writing", "C:\\sake-verpick\\held.dll");
    CloseHandle(held);
    DeleteFileA("held.dll");
    SetCurrentDirectoryA("C:\\");
    RemoveDirectoryA("sake-verpick");
    put("verlangpick: exit\r\n");
    ExitProcess(42);
}
