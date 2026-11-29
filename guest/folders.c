/*
 * ディレクトリを作る・消すとファイルを消す縦断シナリオ (kernel32 の CreateDirectoryA・RemoveDirectoryA・
 * DeleteFileA と、msvcrt.dll の _mkdir・remove):
 *
 * - CreateDirectoryA: 作れば TRUE、既にあれば (ファイルでも、大文字と小文字だけ違っても) ERROR_ALREADY_EXISTS、
 *   途中のディレクトリが無ければ ERROR_PATH_NOT_FOUND。空の名前と使えない文字の名前。
 * - RemoveDirectoryA: 空のディレクトリを消す。空でなければ ERROR_DIR_NOT_EMPTY、ファイルなら ERROR_DIRECTORY、
 *   無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND。
 * - DeleteFileA: ファイルを消す。ディレクトリなら ERROR_ACCESS_DENIED、無ければ ERROR_FILE_NOT_FOUND、
 *   途中が無ければ ERROR_PATH_NOT_FOUND、FILE_SHARE_DELETE の無いハンドルで開いていれば ERROR_SHARING_VIOLATION。
 * - 成功が最後のエラーを変えるか (呼ぶ前に 0x1234 を置く)。
 * - _mkdir と remove: 成功は 0、失敗は -1 で、errno は OS のエラーを msvcrt の表で写したもの。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"
#include "win.h"

IMPORT int _mkdir(const char *name);
IMPORT int remove(const char *name);

static void result(const char *name, BOOL ok) {
    put(name);
    put(ok ? " ok" : " fail");
    line(" error", GetLastError());
}

static void make(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, CreateDirectoryA(path, NULL));
}

static void unmake(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, RemoveDirectoryA(path));
}

static void erase(const char *name, const char *path) {
    SetLastError(0x1234u);
    result(name, DeleteFileA(path));
}

static void crt(const char *name, int value) {
    put(name);
    line("", (DWORD)value);
    line("errno", (DWORD)*_errno());
    *_errno() = 0;
}

static HANDLE create(const char *path) {
    return CreateFileA(path, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
}

void entry(void) {
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("folders: start\r\n");
    make("mkdir.new", "fold_a");
    make("mkdir.again", "fold_a");
    make("mkdir.other_case", "FOLD_A");
    make("mkdir.inner", "fold_a\\inner");
    make("mkdir.missing_parent", "fold_none\\x");
    make("mkdir.empty", "");
    make("mkdir.bad_name", "fold_?");
    file = create("fold_a\\f.txt");
    line("create.ok", file != INVALID_HANDLE_VALUE);
    make("mkdir.over_file", "fold_a\\f.txt");
    make("mkdir.under_file", "fold_a\\f.txt\\x");
    erase("delete.open", "fold_a\\f.txt");
    CloseHandle(file);
    unmake("rmdir.not_empty", "fold_a");
    unmake("rmdir.file", "fold_a\\f.txt");
    unmake("rmdir.missing", "fold_a\\none");
    unmake("rmdir.missing_parent", "fold_none\\x");
    erase("delete.directory", "fold_a\\inner");
    erase("delete.file", "fold_a\\f.txt");
    erase("delete.again", "fold_a\\f.txt");
    erase("delete.missing_parent", "fold_none\\f.txt");
    unmake("rmdir.inner", "fold_a\\inner");
    unmake("rmdir.other_case", "FOLD_A");
    unmake("rmdir.again", "fold_a");

    *_errno() = 0;
    crt("crt.mkdir", _mkdir("fold_b"));
    crt("crt.mkdir_again", _mkdir("fold_b"));
    crt("crt.mkdir_missing_parent", _mkdir("fold_none\\x"));
    file = create("fold_b\\g.txt");
    CloseHandle(file);
    crt("crt.remove_directory", remove("fold_b"));
    crt("crt.remove", remove("fold_b\\g.txt"));
    crt("crt.remove_again", remove("fold_b\\g.txt"));
    crt("crt.remove_missing_parent", remove("fold_none\\g.txt"));
    unmake("rmdir.crt", "fold_b");
    put("folders: done\r\n");
    ExitProcess(42);
}
