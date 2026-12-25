/*
 * 旗の無い登録の順と、登録と外し方の旗の組み合わせ。
 *
 * - プロセスだけの登録を先にした後の旗の無い登録と、二つ目のファイルの登録の最後のエラー。
 * - 外す旗が登録の旗と違う時の答え。
 */
#include "answer.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT int WINAPI AddFontResourceA(const char *name);
IMPORT int WINAPI AddFontResourceW(const WCHAR *name);
IMPORT int WINAPI AddFontResourceExA(const char *name, DWORD flags, void *reserved);
IMPORT BOOL WINAPI RemoveFontResourceExA(const char *name, DWORD flags, void *reserved);
IMPORT BOOL WINAPI RemoveFontResourceA(const char *name);
IMPORT BOOL WINAPI RemoveFontResourceW(const WCHAR *name);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *out);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE object);

static HDC dc;

static void face(void) {
    static char name[64];
    HGDIOBJ made = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Kikizake 7e471000");
    HGDIOBJ old = SelectObject(dc, made);
    GetTextFaceA(dc, 64, name);
    put(" face ");
    put(name[0] == 'K' && name[8] == ' ' ? "own" : "other");
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(made);
}

static void write_font(const char *name) {
    DWORD written;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0, NULL);
    WriteFile(file, FONT_OS2, sizeof(FONT_OS2), &written, NULL);
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    write_font("kzfirst.ttf");
    write_font("kzother.ttf");
    ANSWER("private", AddFontResourceExA("kzfirst.ttf", 0x10, NULL));
    ANSWER("remove.public.of.private", RemoveFontResourceA("kzfirst.ttf"));
    face();
    ANSWER("public", AddFontResourceA("kzfirst.ttf"));
    ANSWER("other", AddFontResourceA("kzother.ttf"));
    ANSWER("public.again", AddFontResourceA("kzfirst.ttf"));
    ANSWER("remove.private.of.public", RemoveFontResourceExA("kzother.ttf", 0x10, NULL));
    ANSWER("remove.other", RemoveFontResourceA("kzother.ttf"));
    ANSWER("remove.other.again", RemoveFontResourceA("kzother.ttf"));
    ANSWER("remove.first", RemoveFontResourceA("kzfirst.ttf"));
    ANSWER("remove.first.again", RemoveFontResourceA("kzfirst.ttf"));
    ANSWER("remove.first.third", RemoveFontResourceA("kzfirst.ttf"));
    face();
    ANSWER("remove.private", RemoveFontResourceExA("kzfirst.ttf", 0x10, NULL));
    ANSWER("null.private", AddFontResourceExA(NULL, 0x10, NULL));
    ANSWER("null.remove.private", RemoveFontResourceExA(NULL, 0x10, NULL));
    ANSWER("empty.private", AddFontResourceExA("", 0x10, NULL));
    ANSWER("empty.remove.private", RemoveFontResourceExA("", 0x10, NULL));
    ExitProcess(42);
}
