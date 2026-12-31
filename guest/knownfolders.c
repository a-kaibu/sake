/*
 * 特別なフォルダーの道筋と、最後のエラーの覚えを問うゲスト。
 *
 * 番号ごとに子プロセスを起こす。子は番号のフォルダーを二度尋ねてから、利用者・文書・全員のデータ・Windows・フォントの順に尋ね、
 * もう一つの子は先に文書を尋ねてから番号を尋ねる。道筋の利用者のフォルダーは {home}、全員の利用者のフォルダーは {public} にして書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD cb;
    char *reserved;
    char *desktop;
    char *title;
    DWORD fields[8];
    unsigned short show;
    unsigned short reserved2_size;
    unsigned char *reserved2;
    HANDLE input;
    HANDLE output;
    HANDLE error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, void *process_security, void *thread_security,
                                  BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT LONG WINAPI SHGetFolderPathA(HANDLE owner, int folder, HANDLE token, DWORD flags, char *path);
IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **list);
IMPORT BOOL WINAPI SHGetPathFromIDListA(const void *list, char *path);
IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, void *info, DWORD size, DWORD flags);

static const int FOLDERS[] = {0x00, 0x01, 0x03, 0x04, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0D, 0x0E, 0x11, 0x13, 0x15, 0x18, 0x1B, 0x1D,
                              0x1E, 0x1F, 0x20, 0x21, 0x22, 0x27, 0x2F, 0x30, 0x35, 0x36, 0x37, 0x38, 0x3B, 0x3D};
#define COUNT (sizeof FOLDERS / sizeof FOLDERS[0])

static const DWORD IDS[][4] = {
    {0x374DE290u, 0x4565123Fu, 0xC4396491u, 0x7B465E92u}, /* Downloads */
    {0x4C5C32FFu, 0x43B0BB9Du, 0x722DB4B5u, 0xA4AA4EE5u}, /* SavedGames */
    {0x33E28130u, 0x46764E1Eu, 0x39985A83u, 0xBBC33B5Cu}, /* Pictures */
    {0x4BD8D571u, 0x48D36D19u, 0x224297BEu, 0x430E0820u}, /* Music */
    {0x18989B1Du, 0x455B99B5u, 0x7CAB1C84u, 0xFCDDE474u}, /* Videos */
    {0xB4BFCC3Au, 0x424CDB2Cu, 0xE97F29B0u, 0x41C6879Au}, /* Desktop */
    {0x62AB5D82u, 0x4DC3FDC1u, 0x0D07DDA9u, 0x975D491Du}, /* ProgramData */
    {0x5E6C858Fu, 0x47600E22u, 0x33EAFE9Au, 0x7371B617u}, /* Profile */
    {0xF38BF404u, 0x42F21D43u, 0xDE670593u, 0x23FC280Bu}, /* Windows */
    {0xED4824AFu, 0x45A8DCE4u, 0x79FCE281u, 0x34360865u}, /* PublicDocuments */
    {0xFD228CB7u, 0x4AE3AE11u, 0xF3164C86u, 0xFEB80A91u}, /* Fonts */
    {0x905E63B6u, 0x494EC1BFu, 0xB7659CB2u, 0x1AD2D332u}, /* ProgramFiles */
};
#define IDCOUNT (sizeof IDS / sizeof IDS[0])

/* 利用者のフォルダーの道筋は {home}、全員の利用者のフォルダーの道筋は {public} にして書く。 */
static void write_path(const char *path) {
    static const char users[] = "C:\\Users\\";
    static const char common[] = "Public";
    int from = 0;
    while (users[from] != 0 && path[from] == users[from]) {
        from++;
    }
    if (users[from] != 0) {
        put(path);
        return;
    }
    {
        int same = 0;
        while (common[same] != 0 && path[from + same] == common[same]) {
            same++;
        }
        put(common[same] == 0 ? "{public}" : "{home}");
    }
    while (path[from] != 0 && path[from] != '\\') {
        from++;
    }
    put(path + from);
}

static DWORD type_of;

static void ask(const char *label, int folder) {
    char path[300];
    LONG hr;
    DWORD error;
    path[0] = 0;
    SetLastError(1234u);
    hr = SHGetFolderPathA(NULL, folder, NULL, type_of, path);
    type_of = 0;
    error = GetLastError();
    put(label);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(" path=[");
    write_path(path);
    put("]\r\n");
}

static void write_wide(const WCHAR *path) {
    char narrow[300];
    int at = 0;
    while (path[at] != 0 && at < 290) {
        narrow[at] = (char)path[at];
        at++;
    }
    narrow[at] = 0;
    write_path(narrow);
}

static void known(const char *label, int index) {
    WCHAR *path = NULL;
    LONG hr;
    DWORD error;
    SetLastError(1234u);
    hr = SHGetKnownFolderPath(IDS[index], 0, NULL, &path);
    error = GetLastError();
    put(label);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(" path=[");
    if (path != NULL) {
        write_wide(path);
        CoTaskMemFree(path);
    }
    put("]\r\n");
}

static void known_first(int index) {
    known("  ask", index);
    known("  again", index);
    ask("  profile", 0x28);
    ask("  documents", 0x05);
    ask("  programdata", 0x23);
    ask("  windows", 0x24);
    ask("  fonts", 0x14);
}

static void marks(void) {
    ask("  profile", 0x28);
    ask("  documents", 0x05);
    ask("  programdata", 0x23);
    ask("  windows", 0x24);
    ask("  fonts", 0x14);
}

static void created(int folder) {
    ask("  create", folder | 0x8000);
    marks();
}

static void defaulted(int folder) {
    type_of = 1;
    ask("  default", folder);
    ask("  after.default", folder);
    ask("  documents", 0x05);
}

static void located(int folder) {
    void *list = NULL;
    char path[300];
    LONG hr;
    DWORD error;
    path[0] = 0;
    SetLastError(1234u);
    hr = SHGetSpecialFolderLocation(NULL, folder, &list);
    error = GetLastError();
    put("  located hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    if (list != NULL) {
        BOOL got = SHGetPathFromIDListA(list, path);
        put(" got=");
        put_hex((DWORD)got);
        if (!got) {
            const unsigned char *bytes = list;
            int length = 0;
            DWORD items = 0;
            while (bytes[length] != 0 || bytes[length + 1] != 0) {
                length += bytes[length] | (bytes[length + 1] << 8);
                items++;
            }
            put(" items=");
            put_hex(items);
        }
        CoTaskMemFree(list);
    }
    put(" path=[");
    write_path(path);
    put("]\r\n");
    ask("  documents", 0x05);
}

static void known_created(int index) {
    WCHAR *path = NULL;
    LONG hr;
    DWORD error;
    SetLastError(1234u);
    hr = SHGetKnownFolderPath(IDS[index], 0x8000u, NULL, &path);
    error = GetLastError();
    put("  create hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (path != NULL) {
        CoTaskMemFree(path);
    }
    marks();
}

static void localized(void) {
    unsigned int info[88];
    SetLastError(1234u);
    SHGetFileInfoA("C:\\Program Files (x86)", 0, info, sizeof(info), 0x1000u);
    put("  located.icon error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void relocated(const char *label, int folder) {
    void *list = NULL;
    char path[300];
    BOOL got = 0;
    LONG hr;
    DWORD error;
    path[0] = 0;
    SetLastError(1234u);
    hr = SHGetSpecialFolderLocation(NULL, folder, &list);
    error = GetLastError();
    if (list != NULL) {
        got = SHGetPathFromIDListA(list, path);
        CoTaskMemFree(list);
    }
    put(label);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(" got=");
    put_hex((DWORD)got);
    put(" path=[");
    write_path(path);
    put("]\r\n");
}

static void first(int folder) {
    ask("  ask", folder);
    ask("  again", folder);
    ask("  profile", 0x28);
    ask("  documents", 0x05);
    ask("  programdata", 0x23);
    ask("  windows", 0x24);
    ask("  fonts", 0x14);
}

static void after_documents(int folder) {
    ask("  documents.first", 0x05);
    ask("  then", folder);
}

static void run(char *command, DWORD at, DWORD index, char kind) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION child = {0};
    command[at] = (char)('A' + index);
    command[at + 1] = kind;
    startup.cb = sizeof startup;
    if (CreateProcessA(NULL, command, NULL, NULL, TRUE, 0, NULL, NULL, &startup, &child)) {
        WaitForSingleObject(child.process, 0xFFFFFFFFu);
        CloseHandle(child.process);
        CloseHandle(child.thread);
    } else {
        put("  no child\r\n");
    }
}

void entry(void) {
    static char self[300];
    static char command[320];
    LPCSTR line_text = GetCommandLineA();
    DWORD len = 0;
    DWORD i;
    DWORD at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (line_text[len] != 0) {
        len++;
    }
    if (len > 3u && line_text[len - 3u] == '!') {
        int number = line_text[len - 2u] - 'A';
        if (line_text[len - 1u] == 'f') {
            first(FOLDERS[number]);
        } else if (line_text[len - 1u] == 'd') {
            after_documents(FOLDERS[number]);
        } else if (line_text[len - 1u] == 'c') {
            created(FOLDERS[number]);
        } else if (line_text[len - 1u] == 't') {
            defaulted(FOLDERS[number]);
        } else if (line_text[len - 1u] == 'l') {
            located(FOLDERS[number]);
        } else if (line_text[len - 1u] == 'm') {
            relocated("  relocated.first", FOLDERS[number]);
            relocated("  relocated.again", FOLDERS[number]);
            relocated("  relocated.create", FOLDERS[number] | 0x8000);
        } else if (line_text[len - 1u] == 'z') {
            localized();
            ask("  localized", FOLDERS[number]);
        } else if (line_text[len - 1u] == 'y') {
            localized();
            known("  localized", number);
        } else if (line_text[len - 1u] == 'g') {
            known_created(number);
        } else if (line_text[len - 1u] == 'k') {
            known_first(number);
        } else {
            ask("  documents.first", 0x05);
            known("  then", number);
        }
        ExitProcess(0);
    }
    len = GetModuleFileNameA(NULL, self, sizeof self);
    command[at++] = '"';
    for (i = 0; i < len; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    command[at++] = '!';
    for (i = 0; i < COUNT; i++) {
        put("folder ");
        put_hex((DWORD)FOLDERS[i]);
        put("\r\n");
        run(command, at, i, 'f');
        run(command, at, i, 'd');
        run(command, at, i, 'c');
        run(command, at, i, 't');
        run(command, at, i, 'l');
        run(command, at, i, 'z');
        run(command, at, i, 'm');
    }
    for (i = 0; i < IDCOUNT; i++) {
        put("known ");
        put_hex(IDS[i][0]);
        put("\r\n");
        run(command, at, i, 'k');
        run(command, at, i, 'e');
        run(command, at, i, 'g');
        run(command, at, i, 'y');
    }
    ExitProcess(42);
}
