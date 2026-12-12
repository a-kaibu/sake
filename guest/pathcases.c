/*
 * ファイルの名前の縁の測定 (kernel32 — resolve の扱わない形が実機で何を返すか):
 *
 * - 点または空白で終わる名前: 既存のファイル・ディレクトリに着くか、剥がれるか。
 * - コロン (ストリーム)、DOS のデバイスの名前、UNC、C: 以外のドライブ、長い名前の境界。
 * - 根・現在のディレクトリだけの道筋、空の名前。
 * - GetFileAttributesA (副作用なし) を主に、CreateFileA と CreateDirectoryA でも確かめる。
 * - NULL の名前は最後 (クラッシュするなら以降の測定が死なないように)。
 */
#include "out.h"
#include "win.h"

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    char name[260];
    char alternate[14];
} WIN32_FIND_DATAA;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, WIN32_FIND_DATAA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);

static void attr(const char *name, const char *path) {
    SetLastError(0x1234u);
    DWORD got = GetFileAttributesA(path);
    put(name);
    line(" attr", got);
    line(" error", GetLastError());
}

static void open_ro(const char *name, const char *path) {
    SetLastError(0x1234u);
    HANDLE h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    put(name);
    line(" open", (DWORD)(h != INVALID_HANDLE_VALUE));
    line(" error", GetLastError());
    if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
}

static void mkdir_(const char *name, const char *path) {
    SetLastError(0x1234u);
    BOOL ok = CreateDirectoryA(path, NULL);
    put(name);
    line(" mkdir", (DWORD)(ok != 0));
    line(" error", GetLastError());
    if (ok) RemoveDirectoryA(path);
}

static void mk(const char *path, const char *body) {
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD written;
    WriteFile(h, body, lstrlenA(body), &written, NULL);
    CloseHandle(h);
}

void entry(void) {
    char longname[300];
    char longinner[300];
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathcases: start\r\n");

    mk("pcfile.txt", "x");
    CreateDirectoryA("pcdir", NULL);

    /* 点・空白で終わる名前 — 既存への到達 */
    attr("attr.dot_file", "pcfile.txt.");
    attr("attr.dot_nodot", "pcfile.");
    attr("attr.space_file", "pcfile.txt ");
    attr("attr.dot2_file", "pcfile.txt..");
    attr("attr.dotspace", "pcfile.txt. ");
    attr("attr.dir_dot", "pcdir.");
    attr("attr.dir_space", "pcdir ");
    open_ro("open.dot_file", "pcfile.txt.");
    open_ro("open.space_file", "pcfile.txt ");

    /* UNC */
    attr("attr.unc", "\\\\server\\share\\x");
    attr("attr.unc_root", "\\\\server\\share");
    attr("attr.device_ns", "\\\\?\\C:\\pcfile.txt");
    attr("attr.device_ns2", "\\\\.\\C:\\pcfile.txt");

    /* C: 以外のドライブ */
    attr("attr.drive_d", "D:\\pcfile.txt");
    attr("attr.drive_q", "Q:\\pcfile.txt");
    attr("attr.drive_rel", "D:pcfile.txt");

    /* 根・現在のディレクトリだけの道筋 */
    attr("attr.root", "C:\\");
    attr("attr.root_rel", "\\");
    attr("attr.dot", ".");
    attr("attr.dotdot", "..");
    attr("attr.empty", "");
    mkdir_("mkdir.dot", ".");
    mkdir_("mkdir.root", "C:\\");

    /* 長い名前の境界 — 259/260/261 文字 (終わりの 0 を含めない) */
    for (i = 0; i < 299; i++) longname[i] = 'a';
    longname[259] = 0;
    attr("attr.len259", longname);
    longname[260] = 0;
    attr("attr.len260", longname);
    longname[261] = 0;
    attr("attr.len261", longname);
    for (i = 0; i < 299; i++) longinner[i] = 'a';
    longinner[0] = 'C'; longinner[1] = ':'; longinner[2] = '\\';
    for (i = 3; i < 299; i++) longinner[i] = 'a';
    longinner[259] = 0;
    attr("attr.abs_len259", longinner);
    longinner[261] = 0;
    attr("attr.abs_len261", longinner);
    mkdir_("mkdir.long", longname);

    /* 使えない文字 */
    attr("attr.bad_q", "pcfile?.txt");
    attr("attr.bad_star", "pcfile*.txt");
    attr("attr.bad_bar", "pcfile|x");
    attr("attr.bad_lt", "pcfile<x");
    attr("attr.bad_quote", "pcfile\"x");
    attr("attr.ctrl", "pc\001x");

    /* スラッシュの種類と連続した区切り */
    attr("attr.slash", "pcdir/pcfile.txt");
    attr("attr.dblsep", "pcdir\\\\..\\pcfile.txt");
    mk("pcdir\\pcfile.txt", "y");
    attr("attr.slash2", "pcdir/pcfile.txt");

    /* 点だけの部分と、剥がすと .. になる部分 */
    attr("attr.dots3", "...");
    attr("attr.dots4", "....");
    attr("attr.dotdot_sp", ".. ");
    attr("attr.in_dots3", "pcdir\\...\\pcfile.txt");
    attr("attr.lead_space", " pcfile.txt");
    attr("attr.only_spaces", "   ");

    /* 他の関数での NULL と縁 — CreateFileA・DeleteFileA・SetCurrentDirectoryA・FindFirstFileA */
    {
        HANDLE h;
        WIN32_FIND_DATAA data;
        SetLastError(0x1234u);
        h = CreateFileA(NULL, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
        line("create.null", (DWORD)(h != INVALID_HANDLE_VALUE));
        line(" error", GetLastError());
        if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
        SetLastError(0x1234u);
        line("delete.null", (DWORD)(DeleteFileA(NULL) != 0));
        line(" error", GetLastError());
        SetLastError(0x1234u);
        line("setdir.null", (DWORD)(SetCurrentDirectoryA(NULL) != 0));
        line(" error", GetLastError());
        SetLastError(0x1234u);
        h = FindFirstFileA(NULL, &data);
        line("find.null", (DWORD)(h != INVALID_HANDLE_VALUE));
        line(" error", GetLastError());
        if (h != INVALID_HANDLE_VALUE) FindClose(h);
        SetLastError(0x1234u);
        h = FindFirstFileA("pcfile.txt.", &data);
        line("find.dot", (DWORD)(h != INVALID_HANDLE_VALUE));
        line(" error", GetLastError());
        if (h != INVALID_HANDLE_VALUE) FindClose(h);
        SetLastError(0x1234u);
        h = FindFirstFileA("pcfile.txt:x", &data);
        line("find.colon", (DWORD)(h != INVALID_HANDLE_VALUE));
        line(" error", GetLastError());
        if (h != INVALID_HANDLE_VALUE) FindClose(h);
    }
    /* CreateFileA の縁 — 点・デバイス・ドライブ */
    open_ro("open.dots3", "...");
    open_ro("open.com1", "COM1");
    open_ro("open.nul_ext", "nul.txt");
    open_ro("open.drive_q", "Q:\\x");
    open_ro("open.unc", "\\\\server\\share\\x");
    mkdir_("mkdir.dots3", "...");
    mkdir_("mkdir.traildot", "pcnew.");

    /* 長さの境界の精密な掃引 — 絶対名 C:\aaa... で 254 から 260 */
    {
        int n;
        for (n = 254; n <= 270; n++) {
            char tag[40];
            int i;
            for (i = 0; i < n; i++) longinner[i] = 'a';
            longinner[0] = 'C'; longinner[1] = ':'; longinner[2] = '\\';
            longinner[n] = 0;
            tag[0] = 'a'; tag[1] = 'b'; tag[2] = 's'; tag[3] = '_';
            tag[4] = (char)('0' + (n / 100));
            tag[5] = (char)('0' + ((n / 10) % 10));
            tag[6] = (char)('0' + (n % 10));
            tag[7] = 0;
            attr(tag, longinner);
        }
        /* 相対名の同じ掃引 — 深さの影響があるか */
        for (n = 254; n <= 260; n++) {
            char tag[40];
            int i;
            for (i = 0; i < n; i++) longinner[i] = 'a';
            longinner[n] = 0;
            tag[0] = 'r'; tag[1] = 'e'; tag[2] = 'l'; tag[3] = '_';
            tag[4] = (char)('0' + (n / 100));
            tag[5] = (char)('0' + ((n / 10) % 10));
            tag[6] = (char)('0' + (n % 10));
            tag[7] = 0;
            attr(tag, longinner);
        }
        /* 部分的に長い名前 — 各部分が 255 を超えるとき */
        for (n = 0; n < 256; n++) longinner[n] = 'a';
        longinner[256] = 0;
        attr("attr.comp256", longinner);
        longinner[255] = 0;
        attr("attr.comp255", longinner);
    }

    /* コロン — ストリーム */
    attr("attr.colon_stream", "pcfile.txt:strm");
    attr("attr.colon_data", "pcfile.txt:$DATA");
    attr("attr.colon_bare", "pcfile.txt:");
    attr("attr.colon_c", "C:pcfile.txt");
    open_ro("open.colon_stream", "pcfile.txt:strm");
    mkdir_("mkdir.colon", "pcnewdir:x");


    /* DOS のデバイス */
    attr("attr.nul", "NUL");
    attr("attr.nul_lower", "nul");
    attr("attr.nul_ext", "nul.txt");
    attr("attr.con", "CON");
    attr("attr.com1", "COM1");
    attr("attr.lpt1", "LPT1");
    attr("attr.nul_path", "pcdir\\nul");
    attr("attr.nul_deep", "pcdir\\x\\nul");
    open_ro("open.nul", "NUL");
    mkdir_("mkdir.nul", "nul");


    attr("attr.null", NULL);

    put("pathcases: done\r\n");
    ExitProcess(42);
}
