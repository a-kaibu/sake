/*
 * 実行ファイル自身でないファイルの版の情報の縦断シナリオ (version の GetFileVersionInfoSizeA・GetFileVersionInfoA)。体験版
 * c02c の Inno Setup の子は、一時のディレクトリに書き出した _shfoldr.dll の版を GetFileVersionInfoSizeA で問う。
 *
 * 自分の実行ファイルを読み、そのままの写し (copy)、DLL の印を立てた写し (dll)、資源のディレクトリを消した写し (bare)、
 * 実行ファイルでない文字のファイル (text)、2 バイトの MZ だけのファイル (mz)、空のファイル (empty) を隣に書き、それぞれに
 * ついて、大きさの答え・最後のエラー (前に 1234 にする)・ハンドルの出力 (前に 0x5A5A5A5A)、答えの大きさ (0 なら 600) の入れ物
 * (0xCC で埋める) への GetFileVersionInfoA の答えと最後のエラー、入れ物が自分の実行ファイルの版の情報の入れ物と同じか、
 * 0xCC のままかを書く。資源は guest/verother.rc。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(const char *name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(const char *name, DWORD handle, DWORD size, void *data);

#define MARK 1234u
#define SIZE 4096u
#define MOST 65536u

static unsigned char image[MOST];
static unsigned char own[SIZE];
static unsigned char block[SIZE];

static DWORD word_at(const unsigned char *p) {
    return (DWORD)p[0] | (DWORD)p[1] << 8 | (DWORD)p[2] << 16 | (DWORD)p[3] << 24;
}

static void save(const char *name, const unsigned char *bytes, DWORD size) {
    DWORD wrote = 0;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (size != 0) {
        WriteFile(file, bytes, size, &wrote, NULL);
    }
    CloseHandle(file);
}

static void ask(const char *label, const char *name) {
    DWORD handle = 0x5A5A5A5Au;
    DWORD size, error, i, same = 1, untouched = 1;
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
    for (i = 0; i < SIZE; i++) {
        block[i] = 0xCC;
    }
    SetLastError(MARK);
    ok = GetFileVersionInfoA(name, 0, size == 0 ? 600 : size, block);
    error = GetLastError();
    for (i = 0; i < SIZE; i++) {
        if (block[i] != own[i]) {
            same = 0;
        }
        if (block[i] != 0xCC) {
            untouched = 0;
        }
    }
    put(label);
    put(".info=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put(" same_as_own=");
    put_hex(same);
    put(" untouched=");
    put_hex(untouched);
    put("\r\n");
    DeleteFileA(name);
}

void entry(void) {
    static const unsigned char text[] = "This is a plain text file, not an executable. It is longer than sixty-four bytes.\r\n";
    char path[260];
    DWORD got = 0, i, header, size, handle;
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verother: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, image, MOST, &got, NULL);
    CloseHandle(file);
    for (i = 0; i < SIZE; i++) {
        own[i] = 0xCC;
    }
    size = GetFileVersionInfoSizeA(path, &handle);
    GetFileVersionInfoA(path, 0, size, own);
    header = word_at(image + 60);
    save("verother.copy.tmp", image, got);
    ask("copy", "verother.copy.tmp");
    /* IMAGE_FILE_HEADER の Characteristics に IMAGE_FILE_DLL (0x2000) を立てる。 */
    image[header + 23] |= 0x20;
    save("verother.dll.tmp", image, got);
    ask("dll", "verother.dll.tmp");
    /* 資源のディレクトリ (DataDirectory の 2) を消す。 */
    for (i = 0; i < 8; i++) {
        image[header + 24 + 96 + 16 + i] = 0;
    }
    save("verother.bare.tmp", image, got);
    ask("bare", "verother.bare.tmp");
    save("verother.text.tmp", text, sizeof text - 1);
    ask("text", "verother.text.tmp");
    save("verother.mz.tmp", image, 2);
    ask("mz", "verother.mz.tmp");
    save("verother.empty.tmp", image, 0);
    ask("empty", "verother.empty.tmp");
    put("verother: exit\r\n");
    ExitProcess(42);
}
