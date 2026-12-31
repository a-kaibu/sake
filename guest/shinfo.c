/*
 * shell32 の SHGetFileInfoA の、名前・型の名前・属性・実行形式の種類・イメージ一覧の番号の縦断シナリオ。
 *
 * 自分のディレクトリに si.dir を作り、その中のファイル・ディレクトリ・無い名前を、旗と属性を変えて尋ねる。SHFILEINFOA は
 * 呼ぶ前に 0xAA で埋め、触れた欄だけを書く。道筋は書かない。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

typedef unsigned int UINT;

typedef struct {
    HANDLE icon;
    int index;
    DWORD attributes;
    char display[260];
    char type[80];
} FILEINFO;

IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, FILEINFO *info, UINT size, UINT flags);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR sub, DWORD reserved, char *class_name, DWORD options, DWORD access,
                                   void *security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR sub);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, char *class_name,
                                 DWORD *class_length, void *time);

#define MARK 0x1234
#define USE 0x10u
#define DISPLAY 0x200u
#define TYPE 0x400u
#define ATTRIBUTES 0x800u
#define EXETYPE 0x2000u
#define SYSINDEX 0x4000u
#define NORMAL 0x80u
#define DIRECTORY 0x10u

static FILEINFO info;

static void ask(const char *name, LPCSTR file, DWORD attributes, UINT flags) {
    unsigned char *bytes = (unsigned char *)&info;
    DWORD i, value, error;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    value = SHGetFileInfoA(file, attributes, &info, sizeof info, flags);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(flags & EXETYPE ? value : value != 0);
    put(" error=");
    put_hex(error);
    if (info.icon != (HANDLE)0xAAAAAAAAu) {
        put(" icon=");
        put_hex(info.icon != NULL);
    }
    if ((DWORD)info.index != 0xAAAAAAAAu) {
        put(" index=");
        put_hex((DWORD)info.index);
    }
    if (info.attributes != 0xAAAAAAAAu) {
        put(" attributes=");
        put_hex(info.attributes);
    }
    if ((unsigned char)info.display[0] != 0xAA) {
        put(" display=[");
        put(info.display);
        put("]");
    }
    if ((unsigned char)info.type[0] != 0xAA) {
        put(" type=[");
        put(info.type);
        put("]");
    }
    put("\r\n");
}

static void create(const char *name) {
    DWORD written = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "x", 1, &written, NULL);
    CloseHandle(file);
}

static const char *const NAMES[] = {
    "a.txt",   "a.TXT",   "a.exe",   "a.dll",   "a.bat",      "a.ini",    "a.log",   "a.bmp",  "a.png",
    "a.jpg",   "a.zip",   "a.htm",   "a.lnk",   "a.sakeq",    "a.a.b",    "noext",   ".dot",   "trail.",
    "C:\\",    "C:",      "sub\\a.txt", "sub/a.txt", "C:\\Windows", "a b.doc", "a.sys", "a.com", "a.ttf",
};

static void sweep(const char *label, DWORD attributes, UINT flags) {
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        put(label);
        put(" ");
        put(NAMES[i]);
        put(" ");
        ask("", NAMES[i], attributes, flags);
    }
}


#define CLASSES_ROOT ((HANDLE)(LONG)0x80000000)
#define CURRENT_USER ((HANDLE)(LONG)0x80000001)

static void set(const char *path, const char *name, const char *text) {
    HANDLE key = NULL;
    if (RegCreateKeyExA(CURRENT_USER, path, 0, NULL, 0, 0x20006, NULL, &key, NULL) == 0) {
        RegSetValueExA(key, name, 0, 1, text, length(text) + 1);
        RegCloseKey(key);
    }
}

/* 自分で登録した種類。終われば消す。 */
static void registered(void) {
    set("Software\\Classes\\.sakereg", NULL, "sake.probe.type");
    set("Software\\Classes\\sake.probe.type", NULL, "Sake Probe Document");
    set("Software\\Classes\\.sakeshow", NULL, "sake.probe.shown");
    set("Software\\Classes\\sake.probe.shown", NULL, "Sake Shown Document");
    set("Software\\Classes\\sake.probe.shown", "AlwaysShowExt", "");
    set("Software\\Classes\\.sakebare", NULL, "sake.probe.unnamed");
    set("Software\\Classes\\sake.probe.unnamed", "other", "x");
    set("Software\\Classes\\.sakeempty", "Content Type", "text/plain");
    ask("registered", "a.sakereg", NORMAL, USE | TYPE | DISPLAY);
    ask("registered upper", "A.SAKEREG", NORMAL, USE | TYPE | DISPLAY);
    ask("registered shown", "a.sakeshow", NORMAL, USE | TYPE | DISPLAY);
    ask("registered without a name", "a.sakebare", NORMAL, USE | TYPE | DISPLAY);
    ask("extension without a type", "a.sakeempty", NORMAL, USE | TYPE | DISPLAY);
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\.sakereg");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\sake.probe.type");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\.sakeshow");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\sake.probe.shown");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\.sakebare");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\sake.probe.unnamed");
    RegDeleteKeyA(CURRENT_USER, "Software\\Classes\\.sakeempty");
}

static int plain_type(const char *extension, const char *type) {
    DWORD i = 0;
    for (; extension[i + 1] != 0; i++) {
        char upper = extension[i + 1];
        upper = upper >= 'a' && upper <= 'z' ? (char)(upper - 32) : upper;
        if (type[i] != upper) {
            return 0;
        }
    }
    return type[i] == ' ' && type[i + 1] == 'F' && type[i + 2] == 'i' && type[i + 3] == 'l' && type[i + 4] == 'e' && type[i + 5] == 0;
}

/* 登録された拡張子のうち、型の名前が「拡張子 File」でないか、名前を隠すもの。 */
static void enumerate(void) {
    static char name[260], file[280];
    DWORD index;
    for (index = 0; index < 20000; index++) {
        DWORD size = sizeof name, i;
        int hidden;
        if (RegEnumKeyExA(CLASSES_ROOT, index, name, &size, NULL, NULL, NULL, NULL) != 0) {
            break;
        }
        if (name[0] != '.') {
            continue;
        }
        file[0] = 'a';
        for (i = 0; name[i] != 0; i++) {
            file[i + 1] = name[i];
        }
        file[i + 1] = 0;
        if (!SHGetFileInfoA(file, NORMAL, &info, sizeof info, USE | TYPE | DISPLAY)) {
            continue;
        }
        hidden = info.display[0] == 'a' && info.display[1] == 0;
        if (hidden || !plain_type(name, info.type)) {
            put("registry ");
            put(name);
            put("|");
            put(info.type);
            put("|");
            put(hidden ? "hidden" : "shown");
            put("\r\n");
        }
    }
}

void entry(void) {
    static char base[300];
    DWORD length, i, slash = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shinfo: start\r\n");
    length = GetModuleFileNameA(NULL, base, 260);
    for (i = 0; i < length; i++) {
        if (base[i] == '\\') {
            slash = i;
        }
    }
    base[slash] = 0;
    SetCurrentDirectoryA(base);
    CreateDirectoryA("si.dir", NULL);
    SetCurrentDirectoryA("si.dir");

    sweep("type by attributes", NORMAL, USE | TYPE);
    sweep("display by attributes", NORMAL, USE | DISPLAY);
    ask("directory type by attributes", "plain", DIRECTORY, USE | TYPE);
    ask("directory with extension by attributes", "a.txt", DIRECTORY, USE | TYPE);
    ask("zero attributes", "a.txt", 0, USE | TYPE);
    ask("all by attributes", "a.txt", NORMAL, USE | TYPE | DISPLAY | ATTRIBUTES);
    ask("attributes of attributes", "plain", DIRECTORY, USE | ATTRIBUTES);
    ask("empty name by attributes", "", NORMAL, USE | TYPE | DISPLAY);

    create("f.txt");
    create("g.sakeq");
    create("plain");
    CreateDirectoryA("folder.txt", NULL);
    ask("existing type", "f.txt", 0, TYPE);
    ask("existing display", "f.txt", 0, DISPLAY);
    ask("existing upper", "F.TXT", 0, DISPLAY | TYPE);
    ask("existing unknown", "g.sakeq", 0, DISPLAY | TYPE);
    ask("existing no extension", "plain", 0, DISPLAY | TYPE);
    ask("existing directory", "folder.txt", 0, DISPLAY | TYPE);
    ask("existing attributes", "f.txt", 0, ATTRIBUTES);
    ask("existing directory attributes", "folder.txt", 0, ATTRIBUTES);
    ask("existing both", "f.txt", 0x10, DISPLAY | TYPE | ATTRIBUTES);
    ask("missing type", "none.txt", 0, TYPE);
    ask("missing display", "none.txt", 0, DISPLAY);
    ask("missing directory", "none\\none.txt", 0, TYPE);
    ask("root", "C:\\", 0, DISPLAY | TYPE);
    ask("windows", "C:\\Windows", 0, DISPLAY | TYPE | ATTRIBUTES);
    ask("no flags", "f.txt", 0, 0);
    ask("only attributes flag", "f.txt", NORMAL, USE);

    ask("exe type of missing", "none.exe", 0, EXETYPE);
    ask("exe type of text", "f.txt", 0, EXETYPE);
    ask("exe type of self", base, 0, EXETYPE);
    {
        static char self[300];
        GetModuleFileNameA(NULL, self, 260);
        ask("exe type of program", self, 0, EXETYPE);
    }
    ask("exe type of console system program", "C:\\Windows\\system32\\cmd.exe", 0, EXETYPE);
    ask("exe type of window system program", "C:\\Windows\\notepad.exe", 0, EXETYPE);
    ask("exe type by attributes", "a.exe", NORMAL, EXETYPE | USE);

    ask("index file", "a.txt", NORMAL, USE | SYSINDEX);
    ask("index file small", "a.txt", NORMAL, USE | SYSINDEX | 1);
    ask("index directory", "plain", DIRECTORY, USE | SYSINDEX);
    ask("index unknown", "a.sakeq", NORMAL, USE | SYSINDEX);
    ask("index existing", "f.txt", 0, SYSINDEX);
    ask("icon by attributes", "a.txt", NORMAL, USE | 0x100);
    ask("icon small by attributes", "plain", DIRECTORY, USE | 0x101);

    create("r.txt");
    create("h.txt");
    create("e.exe");
    create("z.zip");
    create("l.lnk");
    SetFileAttributesA("r.txt", 1);
    SetFileAttributesA("h.txt", 2);
    ask("attributes of read only", "r.txt", 0, ATTRIBUTES);
    ask("attributes of hidden", "h.txt", 0, ATTRIBUTES);
    ask("attributes of program", "e.exe", 0, ATTRIBUTES);
    ask("attributes of archive", "z.zip", 0, ATTRIBUTES);
    ask("attributes of shortcut", "l.lnk", 0, ATTRIBUTES);
    ask("attributes of unknown", "g.sakeq", 0, ATTRIBUTES);
    CreateDirectoryA("folder.txt\\inner", NULL);
    ask("attributes of parent directory", "folder.txt", 0, ATTRIBUTES);
    RemoveDirectoryA("folder.txt\\inner");
    ask("attributes of root", "C:\\", 0, ATTRIBUTES);
    ask("attributes of current", ".", 0, ATTRIBUTES);
    ask("type of current", ".", 0, TYPE | DISPLAY);
    ask("type of parent", "..\\si.dir", 0, TYPE | DISPLAY);
    SetFileAttributesA("r.txt", 0x80);
    DeleteFileA("r.txt");
    SetFileAttributesA("h.txt", 0x80);
    DeleteFileA("h.txt");
    DeleteFileA("e.exe");
    DeleteFileA("z.zip");
    DeleteFileA("l.lnk");
    registered();
    enumerate();
    DeleteFileA("f.txt");
    DeleteFileA("g.sakeq");
    DeleteFileA("plain");
    RemoveDirectoryA("folder.txt");
    SetCurrentDirectoryA("..");
    RemoveDirectoryA("si.dir");
    put("shinfo: end\r\n");
    ExitProcess(42);
}
