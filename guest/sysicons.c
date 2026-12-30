/*
 * システムのイメージ一覧を使う SHGetFileInfoW と、CSIDL_NETWORK の ITEMIDLIST。7-Zip File Manager は起動のときに
 * ドライブの一覧・文書・ネットワークの番号を SHGFI_PIDL で尋ね、一覧のファイルは SHGFI_USEFILEATTRIBUTES で尋ねる。
 * アイコンの番号は機械ごとに違うので、等しさだけを書く。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

typedef struct {
    HANDLE icon;
    int index;
    DWORD attributes;
    unsigned short name[260];
    unsigned short kind[80];
} FILEINFOW;

IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **idl);
IMPORT BOOL WINAPI SHGetPathFromIDListW(const void *idl, unsigned short *path);
IMPORT HANDLE WINAPI SHGetFileInfoW(const void *path, DWORD attributes, FILEINFOW *info, DWORD size, DWORD flags);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *x, int *y);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT void WINAPI ILFree(void *idl);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234
#define ASKS 7

static FILEINFOW info;
static unsigned short wide[600];
static HANDLE large;
static HANDLE small;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 呼び出しの前に 0xEE で埋めた構造体の、書かれた最後のバイトの次の位置。 */
static DWORD written(const void *start, DWORD size) {
    const unsigned char *bytes = start;
    while (size != 0 && bytes[size - 1] == 0xEE) {
        size--;
    }
    return size;
}

static HANDLE ask(const char *label, const void *path, DWORD attributes, DWORD flags) {
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i;
    DWORD error;
    HANDLE got;
    for (i = 0; i < sizeof(info); i++) {
        bytes[i] = 0xEE;
    }
    SetLastError(MARK);
    got = SHGetFileInfoW(path, attributes, &info, sizeof(info), flags);
    error = GetLastError();
    put(label);
    field("got", got != NULL);
    field("large", got == large);
    field("small", got == small);
    field("icon", (DWORD)(__SIZE_TYPE__)info.icon);
#ifndef _WIN64
    field("indexed", info.index >= 0 && got != NULL && info.index < ImageList_GetImageCount(got));
#endif
    field("attributes", info.attributes);
    field("written", written(&info, sizeof(info)));
    field("name", written(info.name, sizeof(info.name)));
    field("kind", written(info.kind, sizeof(info.kind)));
    field("error", error);
    put("\r\n");
    return got;
}

static void list_size(const char *label, HANDLE list) {
    int x = 0;
    int y = 0;
    SetLastError(MARK);
#ifdef _WIN64
    (void)list;
#else
    ImageList_GetIconSize(list, &x, &y);
#endif
    put(label);
    field("x", (DWORD)x);
    field("y", (DWORD)y);
    field("error", GetLastError());
    put("\r\n");
}

static void folder(const char *label, int number) {
    void *idl = NULL;
    const unsigned char *at;
    DWORD items = 0;
    LONG result;
    BOOL path;
    SetLastError(MARK);
    result = SHGetSpecialFolderLocation(NULL, number, &idl);
    put(label);
    field("location", (DWORD)result);
    field("error", GetLastError());
    for (at = idl; at != NULL && (at[0] | at[1]) != 0; at += at[0] + 256 * at[1]) {
        items++;
    }
    field("items", items);
    wide[0] = 0xEEEE;
    SetLastError(MARK);
    path = SHGetPathFromIDListW(idl, wide);
    field("path", (DWORD)path);
    field("first", wide[0] == 0 ? 0 : 1);
    field("error", GetLastError());
    put("\r\n");
    ask(label, idl, 0x10, 0x4008);
    ask(label, idl, 0x10, 0x4009);
    ILFree(idl);
}

/* 拡張子ごとのアイコンの番号が、表の前のどの名前の番号と同じか。 */
static void groups(void) {
    static const struct {
        const char *label;
        const unsigned short *name;
        DWORD attributes;
    } EXTENSIONS[] = {
        {"zzqq", L"name.zzqq", 0x80},
        {"txt", L"name.txt", 0x80},
        {"log", L"name.log", 0x80},
        {"ini", L"name.ini", 0x80},
        {"inf", L"name.inf", 0x80},
        {"dll", L"name.dll", 0x80},
        {"sys", L"name.sys", 0x80},
        {"exe", L"name.exe", 0x80},
        {"com", L"name.com", 0x80},
        {"bat", L"name.bat", 0x80},
        {"cmd", L"name.cmd", 0x80},
        {"chm", L"name.chm", 0x80},
        {"bmp", L"name.bmp", 0x80},
        {"png", L"name.png", 0x80},
        {"jpg", L"name.jpg", 0x80},
        {"gif", L"name.gif", 0x80},
        {"zip", L"name.zip", 0x80},
        {"cab", L"name.cab", 0x80},
        {"xml", L"name.xml", 0x80},
        {"htm", L"name.htm", 0x80},
        {"html", L"name.html", 0x80},
        {"msi", L"name.msi", 0x80},
        {"lnk", L"name.lnk", 0x80},
        {"cur", L"name.cur", 0x80},
        {"ico", L"name.ico", 0x80},
        {"ttf", L"name.ttf", 0x80},
        {"sfx", L"name.sfx", 0x80},
        {"7z", L"name.7z", 0x80},
        {"dat", L"name.dat", 0x80},
        {"bin", L"name.bin", 0x80},
        {"TXT", L"name.TXT", 0x80},
        {"DLL", L"name.DLL", 0x80},
        {"path", L"C:\\nowhere\\name.txt", 0x80},
        {"bare", L".txt", 0x80},
        {"dot", L"name.", 0x80},
        {"a0", L"name.txt", 0},
        {"a20", L"name.txt", 0x20},
        {"a21", L"name.txt", 0x21},
        {"dir10", L"plain", 0x10},
        {"dir11", L"name.txt", 0x11},
    };
    static int seen[sizeof(EXTENSIONS) / sizeof(EXTENSIONS[0])];
    DWORD i;
    DWORD j;
    for (i = 0; i < sizeof(EXTENSIONS) / sizeof(EXTENSIONS[0]); i++) {
        SetLastError(MARK);
        SHGetFileInfoW(EXTENSIONS[i].name, EXTENSIONS[i].attributes, &info, sizeof(info), 0x4010);
        seen[i] = info.index;
        for (j = 0; seen[j] != seen[i]; j++) {
        }
        put(EXTENSIONS[i].label);
        put(" same=");
        put(EXTENSIONS[j].label);
        put("\r\n");
    }
}

void entry(void) {
    static const struct {
        const unsigned short *name;
        DWORD attributes;
    } NAMES[ASKS] = {
        {L"a.txt", 0x80}, {L"b.txt", 0x80}, {L"c.zzqq", 0x80}, {L"d.yyqq", 0x80},
        {L"noext", 0x80}, {L"dir", 0x10}, {L"other.txt", 0x10},
    };
    static const char *const LABELS[ASKS] = {"txt", "txt2", "zzqq", "yyqq", "noext", "dir", "dirtxt"};
    int indexes[ASKS];
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysicons: start\r\n");
    large = ask("empty.large", L"", 0, 0x4000);
    small = ask("empty.small", L"", 0, 0x4001);
    large = ask("empty.large", L"", 0, 0x4000);
    small = ask("empty.small", L"", 0, 0x4001);
    list_size("large", large);
    list_size("small", small);
    folder("drives", 0x11);
    folder("personal", 0x05);
    folder("network", 0x12);
    for (i = 0; i < ASKS; i++) {
        ask(LABELS[i], NAMES[i].name, NAMES[i].attributes, 0x4010);
        indexes[i] = info.index;
        ask(LABELS[i], NAMES[i].name, NAMES[i].attributes, 0x4011);
        put(LABELS[i]);
        field("same_small", info.index == indexes[i]);
        for (j = 0; j < i; j++) {
            field(LABELS[j], indexes[i] == indexes[j]);
        }
        put("\r\n");
    }
    groups();
    put("sysicons: end\r\n");
    ExitProcess(42);
}
