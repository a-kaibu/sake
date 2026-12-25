/*
 * 体験版 206195984562 (WinRAR の自己解凍書庫) がファイルを作る前に使う関数の縦断シナリオ (kernel32): 入れ物の長さを大きく偽った
 * MultiByteToWideChar・WideCharToMultiByte と、SetFileAttributesW。各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラー、
 * 変えた後の GetFileAttributesW を書く。作業ディレクトリに作ったものは終わりに消す。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI MultiByteToWideChar(DWORD code_page, DWORD flags, LPCSTR text, int length, WCHAR *wide, int room);
IMPORT int WINAPI WideCharToMultiByte(DWORD code_page, DWORD flags, const WCHAR *wide, int length, char *text, int room, LPCSTR fallback, BOOL *used);
IMPORT BOOL WINAPI SetFileAttributesW(const WCHAR *name, DWORD attributes);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR *name);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);

#define MARK 1234u
#define HUGE_ROOM 0x10000000

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 出力の入れ物の後ろに入力を置き、入れ物の長さを入力の先まで届くと偽る。書くのは入力の手前まで。 */
static void convert(void) {
    static struct {
        WCHAR wide[16];
        char text[16];
        char again[16];
        WCHAR source[16];
    } room;
    static const char NAME[] = "sfx\\bgm.fpk";
    int i;
    for (i = 0; i < 16; i++) {
        room.wide[i] = 0x5555;
        room.again[i] = 0x55;
    }
    for (i = 0; i < 12; i++) {
        room.text[i] = NAME[i];
        room.source[i] = (WCHAR)NAME[i];
    }
    SetLastError(MARK);
    answer("convert.wide", (DWORD)MultiByteToWideChar(0, 0, room.text, -1, room.wide, HUGE_ROOM));
    put("wide");
    for (i = 0; i < 16; i++) {
        put(" ");
        put_hex(room.wide[i]);
    }
    put("\r\n");
    SetLastError(MARK);
    answer("convert.text", (DWORD)WideCharToMultiByte(0, 0, room.source, -1, room.again, HUGE_ROOM, NULL, NULL));
    put("text");
    for (i = 0; i < 16; i++) {
        put(" ");
        put_hex((unsigned char)room.again[i]);
    }
    put("\r\n");
}

static void attributes(const char *label, const WCHAR *name, DWORD bits) {
    SetLastError(MARK);
    put(label);
    put(".");
    put_hex(bits);
    answer(" set", (DWORD)SetFileAttributesW(name, bits));
    SetLastError(MARK);
    answer("  now", GetFileAttributesW(name));
}

void entry(void) {
    static const WCHAR FILE_NAME[] = {'s', 'f', 'x', 'f', 'i', 'l', 'e', '.', 't', 'm', 'p', 0};
    static const WCHAR DIRECTORY[] = {'s', 'f', 'x', 'd', 'i', 'r', '.', 't', 'm', 'p', 0};
    static const WCHAR INSIDE[] = {'s', 'f', 'x', 'd', 'i', 'r', '.', 't', 'm', 'p', '\\', 'x', 0};
    static const WCHAR NOWHERE[] = {'s', 'f', 'x', 'n', 'o', '\\', 'x', 0};
    static const DWORD BITS[] = {0, 1, 2, 4, 0x20, 0x80, 0x10, 0x100};
    HANDLE file;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sfxfile: start\r\n");
    convert();
    attributes("missing", FILE_NAME, 0);
    attributes("nowhere", NOWHERE, 0);
    file = CreateFileA("sfxfile.tmp", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    answer("directory", (DWORD)CreateDirectoryW(DIRECTORY, NULL));
    for (i = 0; i < (int)(sizeof BITS / sizeof BITS[0]); i++) {
        attributes("file", FILE_NAME, BITS[i]);
        attributes("directory", DIRECTORY, BITS[i]);
    }
    attributes("inside", INSIDE, 0);
    attributes("file", FILE_NAME, 0);
    attributes("directory", DIRECTORY, 0);
    answer("delete", (DWORD)DeleteFileA("sfxfile.tmp"));
    answer("remove", (DWORD)RemoveDirectoryA("sfxdir.tmp"));
    put("sfxfile: end\r\n");
    ExitProcess(42);
}
