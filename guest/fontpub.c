/*
 * 旗の無いファイルのフォントの登録 (AddFontResourceA・W と RemoveFontResourceA・W)。
 *
 * - missing.*: 無いファイル。NULL と空の名前。
 * - made.*: 書き手のフォントをファイルに書いて登録し、選べるかと、外した後を読む。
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

void entry(void) {
    static const WCHAR gone[] = {'n', 'o', 'n', 'e', '.', 't', 't', 'f', 0}, empty[] = {0};
    static const WCHAR made[] = {'k', 'z', 'm', 'a', 'd', 'e', '.', 't', 't', 'f', 0};
    HANDLE file;
    DWORD written;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    ANSWER("missing.a", AddFontResourceA("none.ttf"));
    ANSWER("missing.w", AddFontResourceW(gone));
    ANSWER("missing.remove.a", RemoveFontResourceA("none.ttf"));
    ANSWER("missing.remove.w", RemoveFontResourceW(gone));
    ANSWER("null.a", AddFontResourceA(NULL));
    ANSWER("null.remove.a", RemoveFontResourceA(NULL));
    ANSWER("null.remove.w", RemoveFontResourceW(NULL));
    ANSWER("empty.a", AddFontResourceA(""));
    ANSWER("empty.w", AddFontResourceW(empty));
    ANSWER("empty.remove.a", RemoveFontResourceA(""));
    file = CreateFileA("kzmade.ttf", 0x40000000u, 0, NULL, 2, 0, NULL);
    WriteFile(file, FONT_OS2, sizeof(FONT_OS2), &written, NULL);
    CloseHandle(file);
    ANSWER("made.a", AddFontResourceA("kzmade.ttf"));
    face();
    ANSWER("made.again", AddFontResourceW(made));
    ANSWER("made.remove.w", RemoveFontResourceW(made));
    face();
    ANSWER("made.remove.a", RemoveFontResourceA("kzmade.ttf"));
    ANSWER("made.remove.again", RemoveFontResourceA("kzmade.ttf"));
    /* 全て外した後の登録と、W が先の登録、プロセスだけの登録の後の登録で、最後のエラーを見る。 */
    ANSWER("second.w", AddFontResourceW(made));
    ANSWER("second.a", AddFontResourceA("kzmade.ttf"));
    ANSWER("second.remove.a", RemoveFontResourceA("kzmade.ttf"));
    ANSWER("second.remove.w", RemoveFontResourceW(made));
    ANSWER("private.add", AddFontResourceExA("kzmade.ttf", 0x10, NULL));
    ANSWER("after.private", AddFontResourceA("kzmade.ttf"));
    ANSWER("after.private.remove", RemoveFontResourceA("kzmade.ttf"));
    ANSWER("after.private.remove.private", RemoveFontResourceExA("kzmade.ttf", 0x10, NULL));
    ANSWER("zero.ex", AddFontResourceExA("kzmade.ttf", 0, NULL));
    face();
    ANSWER("zero.ex.remove", RemoveFontResourceExA("kzmade.ttf", 0, NULL));
    ExitProcess(42);
}
