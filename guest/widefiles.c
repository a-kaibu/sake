/*
 * W 版のファイルの関数の縦断シナリオ (kernel32 の GetFileAttributesW・CreateFileW)。吉里吉里2 は起動で自分の
 * 実行ファイルを GetFileAttributesW で確かめ、CreateFileW で開く。
 *
 * - GetFileAttributesW: 在るファイル (大文字と小文字を変えた名前、C:\ から始まる名前)、ディレクトリ、無いファイル、
 *   途中の無い道筋、空の名前、使えない文字の答えと最後のエラー。
 * - GetFileAttributesW と A の C:\ (根) の属性。
 * - CreateDirectoryW: 新しいディレクトリ、大文字と小文字だけ違う既にあるもの、ファイルの名前、途中の無い道筋、空の名前、
 *   使えない文字。
 * - CreateFileW: 在るファイルを OPEN_EXISTING で読んで中身、無いファイルの OPEN_EXISTING、在るファイルの CREATE_NEW、
 *   新しいファイルの CREATE_ALWAYS と OPEN_ALWAYS の最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesW(const unsigned short *name);
IMPORT HANDLE WINAPI CreateFileW(const unsigned short *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE template_file);

IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT BOOL WINAPI CreateDirectoryW(const unsigned short *name, void *security);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);

#define OPEN_ALWAYS 4u
#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)

static unsigned short wide[300];
static char full[300];

static const unsigned short *widen(const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0 && i < 299; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

static void attributes(const char *name, const char *path) {
    DWORD answer;
    SetLastError(MARK);
    answer = GetFileAttributesW(widen(path));
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void root_attributes(void) {
    DWORD answer;
    SetLastError(MARK);
    answer = GetFileAttributesA("C:\\");
    put("attr.root_a=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void make_directory(const char *name, const char *path) {
    BOOL answer;
    SetLastError(MARK);
    answer = CreateDirectoryW(widen(path), NULL);
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void open_file(const char *name, const char *path, DWORD access, DWORD how) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileW(widen(path), access, 0, NULL, how, 0x80u, NULL);
    put(name);
    put(" opened=");
    put_hex(file != INVALID);
    put(" error=");
    put_hex(GetLastError());
    if (file != INVALID) {
        char buffer[8];
        DWORD got = 0;
        DWORD i;
        if (access & GENERIC_READ) {
            ReadFile(file, buffer, sizeof buffer, &got, NULL);
            put(" read=");
            for (i = 0; i < got; i++) {
                char one[2];
                one[0] = buffer[i];
                one[1] = 0;
                put(one);
            }
        }
        CloseHandle(file);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE file;
    DWORD written = 0;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("widefiles: start\r\n");
    CreateDirectoryA("wfdir", NULL);
    file = CreateFileA("wfdir\\Data.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(file, "wide", 4, &written, NULL);
    CloseHandle(file);
    GetCurrentDirectoryA(sizeof full, full);
    for (i = 0; full[i] != 0; i++) {
    }
    full[i++] = '\\';
    {
        const char *rest = "WFDIR\\data.TXT";
        DWORD j;
        for (j = 0; rest[j] != 0; j++) {
            full[i++] = rest[j];
        }
        full[i] = 0;
    }

    attributes("attr.file", "wfdir\\Data.txt");
    attributes("attr.case", "WFDIR\\DATA.TXT");
    attributes("attr.full", full);
    attributes("attr.dir", "wfdir");
    attributes("attr.missing", "wfdir\\none.txt");
    attributes("attr.missing_dir", "nodir\\none.txt");
    attributes("attr.empty", "");
    attributes("attr.invalid", "wfdir\\a|b");
    attributes("attr.root", "C:\\");
    root_attributes();

    make_directory("mkdir.new", "wfdir\\Inner");
    make_directory("mkdir.again", "WFDIR\\inner");
    make_directory("mkdir.over_file", "wfdir\\Data.txt");
    make_directory("mkdir.missing_parent", "nodir\\x");
    make_directory("mkdir.empty", "");
    make_directory("mkdir.bad_name", "wfdir\\a|b");
    attributes("attr.inner", "wfdir\\inner");

    open_file("open.existing", "wfdir\\data.TXT", GENERIC_READ, OPEN_EXISTING);
    open_file("open.full", full, GENERIC_READ, OPEN_EXISTING);
    open_file("open.missing", "wfdir\\none.txt", GENERIC_READ, OPEN_EXISTING);
    open_file("open.new_existing", "wfdir\\Data.txt", GENERIC_WRITE, CREATE_NEW);
    open_file("open.always_new", "wfdir\\made.txt", GENERIC_WRITE, CREATE_ALWAYS);
    open_file("open.always_again", "wfdir\\made.txt", GENERIC_WRITE, OPEN_ALWAYS);
    open_file("open.missing_dir", "nodir\\x.txt", GENERIC_READ, OPEN_EXISTING);

    DeleteFileA("wfdir\\made.txt");
    DeleteFileA("wfdir\\Data.txt");
    RemoveDirectoryA("wfdir\\Inner");
    RemoveDirectoryA("wfdir");
    put("widefiles: exit\r\n");
    ExitProcess(42);
}
