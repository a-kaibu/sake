/*
 * 実行ファイルの資源のアイコンの縦断シナリオ (user32 の LoadIconA・DestroyIcon、資源は guest/resicon.rc)。
 * 吉里吉里2 (VCL の Forms の初期化) は Application のアイコンを LoadIconA(実行ファイル, "MAINICON") で読む。その組には
 * 64・48・32・16 の大きさと 32・8・4・1 ビットの像がある。
 *
 * - LoadIconA(実行ファイル, "MAINICON"): 在るか、最後のエラー、二度目と小文字の名前と番号 7 (同じ組) が同じハンドルか。
 * - 無い名前、像の番号 (RT_ICON の 3)、LoadCursorA(実行ファイル, "MAINICON")。
 * - DestroyIcon とその後の LoadIconA (同じハンドルか)。
 *
 * ハンドルの値は実行ごとに違いうるので書かず、在るか、どれと同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);

#define MARK 1234u

static HANDLE first;

static void handle(const char *name, HANDLE value) {
    put(name);
    put(value == NULL ? "=null" : value == first ? "=first" : "=other");
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static HANDLE load(const char *name, HANDLE module, LPCSTR resource) {
    HANDLE got;
    SetLastError(MARK);
    got = LoadIconA(module, resource);
    handle(name, got);
    return got;
}

void entry(void) {
    HANDLE self = GetModuleHandleA(NULL);
    HANDLE cursor;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    first = load("main", self, "MAINICON");
    load("main.again", self, "MAINICON");
    load("main.lower", self, "mainicon");
    load("number", self, (LPCSTR)7);
    load("missing", self, "NOSUCHICON");
    load("image.id", self, (LPCSTR)3);
    SetLastError(MARK);
    cursor = LoadCursorA(self, "MAINICON");
    handle("cursor", cursor);
    SetLastError(MARK);
    line("destroy", (DWORD)DestroyIcon(first));
    line("destroy.error", GetLastError());
    load("after.destroy", self, "MAINICON");
    ExitProcess(42);
}
