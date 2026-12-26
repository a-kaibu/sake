/*
 * ハードリンク (CreateHardLinkA・CreateHardLinkW) の縦断シナリオ。
 *
 * - link: 在る先・無い元・ディレクトリ・無い途中・別の名前からのリンクと、リンクの数。
 * - shared: 一つの名前への書き込み・消すことが、他の名前から見えるか。
 * - pair: 同じファイルの二つの名前の間の移動と写し。後に残る名前と大きさ。
 * - over: 別のファイルを、リンクを持つ名前へ移すか写すときの、残りの名前の中身。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD volume;
    DWORD size_high;
    DWORD size_low;
    DWORD links;
    DWORD index_high;
    DWORD index_low;
} INFORMATION;

IMPORT BOOL WINAPI CreateHardLinkA(LPCSTR name, LPCSTR existing, LPVOID security);
IMPORT BOOL WINAPI CreateHardLinkW(const WCHAR *name, const WCHAR *existing, LPVOID security);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, INFORMATION *information);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT BOOL WINAPI MoveFileExA(LPCSTR from, LPCSTR to, DWORD flags);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[2][300];
    static DWORD turn;
    DWORD i;
    turn ^= 1;
    for (i = 0; text[i] != 0; i++) {
        wide[turn][i] = (unsigned char)text[i];
    }
    wide[turn][i] = 0;
    return wide[turn];
}

static void make(const char *name, const char *text) {
    DWORD done;
    DWORD size = 0;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    while (text[size] != 0) {
        size++;
    }
    WriteFile(file, text, size, &done, NULL);
    CloseHandle(file);
}

/* 名前の大きさとリンクの数。開けなければ両方 0xFFFFFFFF。 */
static void look(const char *name) {
    INFORMATION information;
    HANDLE file = CreateFileA(name, 0, 7, NULL, OPEN_EXISTING, 0x02000000, NULL);
    information.size_low = information.links = 0xFFFFFFFFu;
    if (file != INVALID_HANDLE_VALUE) {
        GetFileInformationByHandle(file, &information);
        CloseHandle(file);
    }
    put(" ");
    put(name);
    put_value(" size", information.size_low);
    put_value(" links", information.links);
}

static void links(void) {
    static const char *const PAIRS[][2] = {
        {"hl\\hard", "hl\\a"},      {"hl\\hard", "hl\\a"},    {"HL\\HARD", "hl\\a"},      {"hl\\hard2", "hl\\none"}, {"hl\\hard2", "hl"},
        {"hl\\hard2", "none\\a"},   {"none\\hard2", "hl\\a"}, {"hl\\sub", "hl\\a"},       {"hl\\a", "hl\\a"},        {"", "hl\\a"},
        {"hl\\hard2", ""},          {"hl\\hard2\\", "hl\\a"}, {"hl\\hard2", "hl\\a\\"},   {"hl\\hard*", "hl\\a"},    {"hl\\sub\\deep", "hl\\hard"},
    };
    DWORD i;
    for (i = 0; i < COUNT(PAIRS); i++) {
        put("link [");
        put(PAIRS[i][0]);
        put("] [");
        put(PAIRS[i][1]);
        put("]");
        SetLastError(MARK);
        answer(" result", (DWORD)CreateHardLinkA(PAIRS[i][0], PAIRS[i][1], NULL));
        look("hl\\a");
        put("\r\n");
    }
    SetLastError(MARK);
    answer("link wide", (DWORD)CreateHardLinkW(widened("hl\\wide"), widened("hl\\a"), NULL));
    look("hl\\wide");
    put("\r\n");
}

static void shared(void) {
    DWORD done;
    HANDLE file = CreateFileA("hl\\hard", GENERIC_WRITE, 7, NULL, OPEN_EXISTING, 0, NULL);
    WriteFile(file, "0123456789", 10, &done, NULL);
    CloseHandle(file);
    put("shared written");
    look("hl\\a");
    look("hl\\sub\\deep");
    put("\r\n");
    SetLastError(MARK);
    answer("shared delete", (DWORD)DeleteFileA("hl\\a"));
    look("hl\\a");
    look("hl\\hard");
    put("\r\n");
    DeleteFileA("hl\\sub\\deep");
    DeleteFileA("hl\\wide");
    DeleteFileA("hl\\hard");
}

static void reset(void) {
    DeleteFileA("hl\\one");
    DeleteFileA("hl\\two");
    DeleteFileA("hl\\other");
    make("hl\\one", "one");
    CreateHardLinkA("hl\\two", "hl\\one", NULL);
    make("hl\\other", "other file");
}

static void seen(const char *name, DWORD value) {
    answer(name, value);
    look("hl\\one");
    look("hl\\two");
    look("hl\\other");
    put("\r\n");
}

static void pairs(void) {
    DWORD flags;
    for (flags = 0; flags < 2; flags++) {
        reset();
        SetLastError(MARK);
        put_value("pair move flags", flags);
        seen(" result", (DWORD)MoveFileExA("hl\\one", "hl\\two", flags));
        reset();
        SetLastError(MARK);
        put_value("pair move case flags", flags);
        seen(" result", (DWORD)MoveFileExA("hl\\one", "hl\\ONE", flags));
        reset();
        SetLastError(MARK);
        put_value("pair copy fail", flags);
        seen(" result", (DWORD)CopyFileA("hl\\one", "hl\\two", (BOOL)flags));
    }
    reset();
    SetLastError(MARK);
    seen("over move result", (DWORD)MoveFileExA("hl\\other", "hl\\two", 1));
    reset();
    SetLastError(MARK);
    seen("over copy result", (DWORD)CopyFileA("hl\\other", "hl\\two", FALSE));
    reset();
    SetLastError(MARK);
    seen("move away result", (DWORD)MoveFileExA("hl\\two", "hl\\sub\\moved", 0));
    look("hl\\sub\\moved");
    put("\r\n");
    DeleteFileA("hl\\sub\\moved");
    DeleteFileA("hl\\one");
    DeleteFileA("hl\\two");
    DeleteFileA("hl\\other");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hardlink: start\r\n");
    CreateDirectoryA("hl", NULL);
    CreateDirectoryA("hl\\sub", NULL);
    make("hl\\a", "linked");
    links();
    shared();
    pairs();
    RemoveDirectoryA("hl\\sub");
    SetLastError(MARK);
    answer("clean", (DWORD)RemoveDirectoryA("hl"));
    put("\r\nhardlink: end\r\n");
    ExitProcess(42);
}
