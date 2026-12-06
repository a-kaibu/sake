/*
 * 実行ファイルの資源のカーソルの縦断シナリオ (user32 の LoadCursorA・LoadIconA・SetCursor・GetCursor・DestroyCursor)。
 * 吉里吉里2 (VCL の TScreen) は実行ファイルの資源から名前 (HBEAM) と番号 (32761 から 32767) のカーソルを LoadCursorA で読む。
 *
 * 資源は guest/rescursor.rc (名前 SAKECUR と番号 5 の RT_GROUP_CURSOR が同じ RT_CURSOR 1 を指す)。組の項目に書いた大きさが
 * 像と違うとき (吉里吉里2 の実行ファイルの形 KRKRCUR と、48x96 の WIDECUR) も読めるかを確かめる。
 * ハンドルの数値は実行ごとに違いうるので書かず、NULL か、どれと同じかだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI SetCursor(HANDLE cursor);
IMPORT HANDLE WINAPI GetCursor(void);
IMPORT BOOL WINAPI DestroyCursor(HANDLE cursor);

#define MARK 1234u
#define ID(n) ((LPCSTR)(DWORD)(n))

static HANDLE named;

static HANDLE loaded(const char *name, HANDLE instance, LPCSTR id) {
    HANDLE cursor;
    SetLastError(MARK);
    cursor = LoadCursorA(instance, id);
    put(name);
    put("=");
    put_hex(cursor != NULL);
    put(" same=");
    put_hex(named != NULL && cursor == named);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return cursor;
}

void entry(void) {
    HANDLE module;
    HANDLE numbered;
    HANDLE arrow;
    HANDLE icon;
    HANDLE previous;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    named = NULL;
    named = loaded("name", module, "SAKECUR");
    loaded("name.again", module, "SAKECUR");
    loaded("name.lower", module, "sakecur");
    numbered = loaded("id", module, ID(5));
    line("id.differs", numbered != named);
    loaded("id.again", module, ID(5)) ;
    loaded("missing.name", module, "NOCUR");
    loaded("missing.id", module, ID(6));
    loaded("image.id", module, ID(1));
    loaded("system.id", module, ID(32512));
    arrow = LoadCursorA(NULL, ID(32512));
    line("arrow.differs", arrow != named);
    SetLastError(MARK);
    icon = LoadIconA(module, "SAKECUR");
    line("icon", icon != NULL);
    line("icon.error", GetLastError());
    SetLastError(MARK);
    previous = SetCursor(named);
    line("set.previous", previous != NULL && previous != named);
    line("set.error", GetLastError());
    line("get.is_named", GetCursor() == named);
    SetLastError(MARK);
    line("destroy.current", (DWORD)DestroyCursor(named));
    line("destroy.current.error", GetLastError());
    SetLastError(MARK);
    line("restore.is_named", SetCursor(previous) == named);
    line("restore.error", GetLastError());
    SetLastError(MARK);
    line("destroy", (DWORD)DestroyCursor(named));
    line("destroy.error", GetLastError());
    SetLastError(MARK);
    line("destroy.again", (DWORD)DestroyCursor(named));
    line("destroy.again.error", GetLastError());
    loaded("name.after_destroy", module, "SAKECUR");
    SetLastError(MARK);
    line("destroy.id", (DWORD)DestroyCursor(numbered));
    line("destroy.id.error", GetLastError());
    loaded("krkr.form", module, "KRKRCUR");
    loaded("wide.form", module, "WIDECUR");
    put("rescursor: exit\r\n");
    ExitProcess(42);
}
