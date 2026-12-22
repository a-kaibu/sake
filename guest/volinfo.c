/*
 * ボリュームとドライブと Windows のディレクトリの縦断シナリオ (kernel32 の GetVolumeInformationA/W・GetDriveTypeW・
 * GetLogicalDrives・GetLogicalDriveStringsW・GetDiskFreeSpaceW・GetDiskFreeSpaceExW・GetWindowsDirectoryW・
 * GetSystemDirectoryW・GetSystemWow64DirectoryW・GetSystemWindowsDirectoryA/W)。
 *
 * 通し番号・ドライブの並び・空きの大きさは機械で変わるので、書くのは答えと最後のエラー、値の間の関係 (A と W が同じ、
 * 入れ物の大きさごとに書くもの) だけ。ラベルは Windows を入れたときの既定の "Windows" の長さだけを書く。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、入れ物を 0x5555 で埋める。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT BOOL WINAPI GetVolumeInformationA(LPCSTR root, char *label, DWORD label_size, DWORD *serial, DWORD *longest, DWORD *flags, char *system, DWORD system_size);
IMPORT BOOL WINAPI GetVolumeInformationW(const WCHAR *root, WCHAR *label, DWORD label_size, DWORD *serial, DWORD *longest, DWORD *flags, WCHAR *system, DWORD system_size);
IMPORT UINT WINAPI GetDriveTypeW(const WCHAR *root);
IMPORT DWORD WINAPI GetLogicalDrives(void);
IMPORT DWORD WINAPI GetLogicalDriveStringsA(DWORD size, char *text);
IMPORT DWORD WINAPI GetLogicalDriveStringsW(DWORD size, WCHAR *text);
IMPORT BOOL WINAPI GetDiskFreeSpaceA(LPCSTR root, DWORD *sectors, DWORD *bytes, DWORD *free_clusters, DWORD *clusters);
IMPORT BOOL WINAPI GetDiskFreeSpaceW(const WCHAR *root, DWORD *sectors, DWORD *bytes, DWORD *free_clusters, DWORD *clusters);
IMPORT BOOL WINAPI GetDiskFreeSpaceExW(const WCHAR *root, unsigned long long *available, unsigned long long *total, unsigned long long *free_bytes);
IMPORT UINT WINAPI GetWindowsDirectoryW(WCHAR *text, UINT size);
IMPORT UINT WINAPI GetSystemDirectoryW(WCHAR *text, UINT size);
IMPORT UINT WINAPI GetSystemWow64DirectoryW(WCHAR *text, UINT size);
IMPORT UINT WINAPI GetSystemWindowsDirectoryA(char *text, UINT size);
IMPORT UINT WINAPI GetSystemWindowsDirectoryW(WCHAR *text, UINT size);

#define MARK 1234u
#define ROOM 300u
#define FILL 0x5555u
#define UNSET 0x55555555u

static WCHAR text_w[ROOM];
static WCHAR system_w[ROOM];
static char text_a[ROOM];
static char system_a[ROOM];
static WCHAR name_w[ROOM];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const WCHAR *widen(const char *text) {
    DWORD i = 0;
    if (text == NULL) {
        return NULL;
    }
    while (text[i] != 0) {
        name_w[i] = (unsigned char)text[i];
        i++;
    }
    name_w[i] = 0;
    return name_w;
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        text_w[i] = system_w[i] = FILL;
        text_a[i] = system_a[i] = 0x55;
    }
}

/* 0 で終わる `text` を文字のまま書く (ASCII でない単位は ?)。 */
static void put_wide(const WCHAR *text) {
    DWORD i;
    char narrow[ROOM];
    for (i = 0; i + 1 < ROOM && text[i] != 0 && text[i] != FILL; i++) {
        narrow[i] = text[i] >= 0x20 && text[i] < 0x7F ? (char)text[i] : '?';
    }
    narrow[i] = 0;
    put(narrow);
}

static DWORD length_w(const WCHAR *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

/* 埋めた値から変わった最後の単位の次。 */
static DWORD touched_w(const WCHAR *text) {
    DWORD i = ROOM;
    while (i > 0 && text[i - 1] == FILL) {
        i--;
    }
    return i;
}

static DWORD touched_a(const char *text) {
    DWORD i = ROOM;
    while (i > 0 && text[i - 1] == 0x55) {
        i--;
    }
    return i;
}

typedef UINT(WINAPI *DIRECTORY_W)(WCHAR *text, UINT size);

/* ディレクトリの名前: 足りる入れ物の答えと、全ての大きさでの返す値と書いた長さ。 */
static void directory(const char *label, DIRECTORY_W ask) {
    DWORD size;
    DWORD full;
    DWORD error;
    fill();
    SetLastError(MARK);
    full = ask(text_w, ROOM);
    error = GetLastError();
    put(label);
    put_value(" result", full);
    put_value(" error", error);
    put_value(" touched", touched_w(text_w));
    put(" text=");
    put_wide(text_w);
    put("\r\n");
    for (size = 0; size <= full + 1; size++) {
        DWORD got;
        fill();
        SetLastError(MARK);
        got = ask(text_w, size);
        error = GetLastError();
        put(label);
        put_value(" size", size);
        put_value(" result", got);
        put_value(" error", error);
        put_value(" touched", touched_w(text_w));
        put("\r\n");
    }
    SetLastError(MARK);
    full = ask(NULL, 0);
    error = GetLastError();
    put(label);
    put_value(".null result", full);
    put_value(" error", error);
    put("\r\n");
}

static UINT WINAPI narrow_windows(WCHAR *text, UINT size) {
    UINT got;
    DWORD i;
    DWORD end;
    got = GetSystemWindowsDirectoryA(text == NULL ? NULL : text_a, size);
    end = touched_a(text_a);
    for (i = 0; text != NULL && i < end; i++) {
        text[i] = (unsigned char)text_a[i];
    }
    return got;
}

static void directories(void) {
    directory("windows", GetWindowsDirectoryW);
    directory("system", GetSystemDirectoryW);
    directory("wow64", GetSystemWow64DirectoryW);
    directory("syswindows", GetSystemWindowsDirectoryW);
    directory("syswindows_a", narrow_windows);
}

static void drive_strings(void) {
    DWORD size;
    DWORD chars;
    DWORD error;
    DWORD i;
    DWORD mask = 0;
    DWORD other_error = 0;
    DWORD other_result = 0;
    DWORD other_length = 0;
    DWORD other_text = 0;
    fill();
    SetLastError(MARK);
    chars = GetLogicalDriveStringsW(ROOM, text_w);
    error = GetLastError();
    GetLogicalDriveStringsA(ROOM, text_a);
    put_value("strings error", error);
    put_value(" touched_minus_result", touched_w(text_w) - chars);
    put("\r\n");
    for (i = 0; i <= chars; i++) {
        other_text += text_w[i] != (unsigned char)text_a[i];
    }
    for (i = 0; i < chars; i += 4) {
        mask |= 1u << (text_w[i] - 'A');
    }
    line("strings.differs_from_a", other_text);
    SetLastError(MARK);
    line("drives.same_as_strings", GetLogicalDrives() == mask);
    line("drives.error", GetLastError());
    line("drives.has_c", (GetLogicalDrives() >> 2) & 1u);
    other_text = 0;
    for (size = 0; size <= chars + 1; size++) {
        DWORD got_a;
        DWORD got;
        fill();
        got_a = GetLogicalDriveStringsA(size, text_a);
        SetLastError(MARK);
        got = GetLogicalDriveStringsW(size, text_w);
        other_error += GetLastError() != MARK;
        other_result += got != got_a;
        other_length += touched_w(text_w) != touched_a(text_a);
    }
    line("strings.sizes.other_error", other_error);
    line("strings.sizes.other_result", other_result);
    line("strings.sizes.other_length", other_length);
}

static const char *const NAMES[] = {
    NULL, "", "C:\\", "c:\\", "C:", "C:/", "\\", "/", ".", "C:\\Windows", "C:\\Windows\\", "C:\\Windows/", "vol.dir", "vol.dir\\", "vol.tmp", "vol.tmp\\",
    "C:\\nothing-here-sake", "C:\\nothing-here-sake\\", "C:\\nothing-here-sake\\deeper\\", "nothing-here-sake\\", "Q:\\", "q:\\", "Q:", "Q:\\x\\", "Q:/", "1:\\", "C:\\\\", "C",
    "C:\\a|b\\", "a|b", " C:\\", "C:\\ ", "\\\\?\\C:\\", "\\\\?\\C:", "\\\\.\\C:\\", "\\\\.\\C:", "\\\\?\\Q:\\",
};

static void put_name(const char *name) {
    put(" [");
    put(name == NULL ? "NULL" : name);
    put("]");
}

/* 失敗したときは出力先の値も書く (成功の値は機械で変わるので書かない)。 */
static void free_line(const char *label, const char *name, DWORD result, DWORD error, const DWORD *four) {
    DWORD i;
    put(label);
    put_name(name);
    put_value(" result", result);
    put_value(" error", error);
    for (i = 0; i < 4; i++) {
        put_value(" value", result ? four[i] != UNSET : four[i]);
    }
    put("\r\n");
}

static void names(void) {
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        const char *name = NAMES[i];
        DWORD serial = 0x55555555u;
        DWORD longest = 0x55555555u;
        DWORD flags = 0x55555555u;
        DWORD result;
        DWORD error;
        DWORD four[4] = {0x55555555u, 0x55555555u, 0x55555555u, 0x55555555u};
        unsigned long long three[3] = {5, 5, 5};
        fill();
        SetLastError(MARK);
        result = (DWORD)GetVolumeInformationW(widen(name), text_w, ROOM, &serial, &longest, &flags, system_w, ROOM);
        error = GetLastError();
        put("volume_w");
        put_name(name);
        put_value(" result", result);
        put_value(" error", error);
        put_value(" longest", longest);
        put_value(" serial_set", serial != 0x55555555u);
        put_value(" flags_set", flags != 0x55555555u);
        put_value(" label_first", result ? 0 : text_w[0]);
        put_value(" system_first", system_w[0]);
        put("\r\n");
        serial = longest = flags = 0x55555555u;
        SetLastError(MARK);
        result = (DWORD)GetVolumeInformationA(name, text_a, ROOM, &serial, &longest, &flags, system_a, ROOM);
        error = GetLastError();
        put("volume_a");
        put_name(name);
        put_value(" result", result);
        put_value(" error", error);
        put_value(" longest", longest);
        put_value(" serial_set", serial != 0x55555555u);
        put_value(" flags_set", flags != 0x55555555u);
        put_value(" label_first", result ? 0 : (unsigned char)text_a[0]);
        put_value(" system_first", (unsigned char)system_a[0]);
        put("\r\n");
        SetLastError(MARK);
        result = GetDriveTypeW(widen(name));
        error = GetLastError();
        put("type_w");
        put_name(name);
        put_value(" result", result);
        put_value(" error", error);
        put("\r\n");
        SetLastError(MARK);
        result = (DWORD)GetDiskFreeSpaceA(name, &four[0], &four[1], &four[2], &four[3]);
        error = GetLastError();
        free_line("free_a", name, result, error, four);
        four[0] = four[1] = four[2] = four[3] = UNSET;
        SetLastError(MARK);
        result = (DWORD)GetDiskFreeSpaceW(widen(name), &four[0], &four[1], &four[2], &four[3]);
        error = GetLastError();
        free_line("free_w", name, result, error, four);
        SetLastError(MARK);
        result = (DWORD)GetDiskFreeSpaceExW(widen(name), &three[0], &three[1], &three[2]);
        error = GetLastError();
        put("free_ex_w");
        put_name(name);
        put_value(" result", result);
        put_value(" error", error);
        put_value(" set", (three[0] != 5) + (three[1] != 5) + (three[2] != 5));
        put_value(" total_matches", result ? three[1] == (unsigned long long)four[3] * four[0] * four[1] : 0);
        put("\r\n");
    }
}

/* ラベルと、ファイルシステムの名前の入れ物の全ての大きさ。大きさは要る大きさ (0 まで) からの差で書く。 */
static void sizes(void) {
    DWORD label_need;
    DWORD system_need;
    DWORD serial = 0;
    DWORD longest = 0;
    DWORD flags = 0;
    DWORD serial_a = 1;
    DWORD longest_a = 1;
    DWORD flags_a = 1;
    DWORD i;
    DWORD differs = 0;
    fill();
    GetVolumeInformationW(widen("C:\\"), text_w, ROOM, &serial, &longest, &flags, system_w, ROOM);
    GetVolumeInformationA("C:\\", text_a, ROOM, &serial_a, &longest_a, &flags_a, system_a, ROOM);
    label_need = length_w(text_w) + 1;
    system_need = length_w(system_w) + 1;
    put_value("a_and_w.serial", serial == serial_a);
    put_value(" longest", longest == longest_a);
    put_value(" flags", flags == flags_a);
    for (i = 0; i < label_need; i++) {
        differs += text_w[i] != (unsigned char)text_a[i];
    }
    for (i = 0; i < system_need; i++) {
        differs += system_w[i] != (unsigned char)system_a[i];
    }
    put_value(" text_differs", differs);
    put_value(" label_touched_minus_need", touched_w(text_w) - label_need);
    put_value(" system_touched_minus_need", touched_w(system_w) - system_need);
    put_value(" label_touched_a_minus_need", touched_a(text_a) - label_need);
    put_value(" system_touched_a_minus_need", touched_a(system_a) - system_need);
    put("\r\n");
    line("longest", longest);
    line("flags", flags);
    line("label.need", label_need);
    put("system=");
    put_wide(system_w);
    put("\r\n");
    for (i = 0; i <= 2 * (system_need + 1) + 1; i++) {
        DWORD size = i / 2;
        BOOL wide = (i & 1u) != 0;
        BOOL done;
        DWORD error;
        serial = longest = flags = 0x55555555u;
        fill();
        SetLastError(MARK);
        done = wide ? GetVolumeInformationW(widen("C:\\"), text_w, ROOM, &serial, &longest, &flags, system_w, size)
                    : GetVolumeInformationA("C:\\", text_a, ROOM, &serial, &longest, &flags, system_a, size);
        error = GetLastError();
        put(wide ? "system_size_w" : "system_size_a");
        put_value(" size", size);
        put_value(" result", (DWORD)done);
        put_value(" error", error);
        put_value(" touched", wide ? touched_w(system_w) : touched_a(system_a));
        put_value(" first", wide ? system_w[0] : (unsigned char)system_a[0]);
        put_value(" longest", longest);
        put_value(" serial_set", serial != 0x55555555u);
        put_value(" flags_set", flags != 0x55555555u);
        put_value(" label_touched_minus_need", (wide ? touched_w(text_w) : touched_a(text_a)) - label_need);
        put("\r\n");
    }
    for (i = 0; i < 2 * (label_need + 1); i++) {
        DWORD size = i / 2;
        BOOL wide = (i & 1u) != 0;
        BOOL done;
        DWORD error;
        serial = longest = flags = 0x55555555u;
        fill();
        SetLastError(MARK);
        done = wide ? GetVolumeInformationW(widen("C:\\"), text_w, size, &serial, &longest, &flags, system_w, ROOM)
                    : GetVolumeInformationA("C:\\", text_a, size, &serial, &longest, &flags, system_a, ROOM);
        error = GetLastError();
        put(wide ? "label_size_w" : "label_size_a");
        put_value(" size", size);
        put_value(" result", (DWORD)done);
        put_value(" error", error);
        put_value(" touched_minus_size", (wide ? touched_w(text_w) : touched_a(text_a)) - size);
        put_value(" longest", longest);
        put_value(" serial_set", serial != 0x55555555u);
        put_value(" flags_set", flags != 0x55555555u);
        put_value(" system_touched", wide ? touched_w(system_w) : touched_a(system_a));
        put("\r\n");
    }
}

/* NULL の出力先と、触れない出力先。 */
/* 答えない名前と、使えない・足りない入れ物を一緒に渡したときの、どちらのエラーが先か。 */
static void both_wrong(void) {
    static const char *const NAMED[] = {"Q:\\", "C:\\Windows", "vol.dir\\", "vol.tmp\\", "C:\\nothing-here-sake\\", "C:\\a|b\\", "", "C:\\"};
    static const DWORD LABEL_SIZES[] = {0, 4, 300};
    DWORD i;
    DWORD j;
    DWORD k;
    for (i = 0; i < sizeof NAMED / sizeof NAMED[0]; i++) {
        put("both_wrong");
        put_name(NAMED[i]);
        for (j = 0; j < 3; j++) {
            for (k = 0; k < 3; k++) {
                SetLastError(MARK);
                put_value(" result", (DWORD)GetVolumeInformationA(NAMED[i], text_a, LABEL_SIZES[j], NULL, NULL, NULL, system_a, k == 2 ? 300 : 2 * k));
                put_value(" error", GetLastError());
            }
        }
        put("\r\n");
    }
}

static void outputs(void) {
    DWORD serial = 0x55555555u;
    SetLastError(MARK);
    line("only_serial_a", (DWORD)GetVolumeInformationA("C:\\", NULL, 0, &serial, NULL, NULL, NULL, 0));
    line("only_serial_a.error", GetLastError());
    line("only_serial_a.set", serial != 0x55555555u);
    SetLastError(MARK);
    line("nothing_a", (DWORD)GetVolumeInformationA("C:\\", NULL, 0, NULL, NULL, NULL, NULL, 0));
    line("nothing_a.error", GetLastError());
    SetLastError(MARK);
    line("nothing_w", (DWORD)GetVolumeInformationW(widen("C:\\"), NULL, 0, NULL, NULL, NULL, NULL, 0));
    line("nothing_w.error", GetLastError());
    SetLastError(MARK);
    line("null_sized_a", (DWORD)GetVolumeInformationA("C:\\", NULL, 100, NULL, NULL, NULL, NULL, 100));
    line("null_sized_a.error", GetLastError());
    SetLastError(MARK);
    line("null_sized_w", (DWORD)GetVolumeInformationW(widen("C:\\"), NULL, 100, NULL, NULL, NULL, NULL, 100));
    line("null_sized_w.error", GetLastError());
}

void entry(void) {
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("volinfo: start\r\n");
    CreateDirectoryA("vol.dir", NULL);
    file = CreateFileA("vol.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    CloseHandle(file);
    directories();
    drive_strings();
    names();
    sizes();
    both_wrong();
    outputs();
    RemoveDirectoryA("vol.dir");
    DeleteFileA("vol.tmp");
    put("volinfo: end\r\n");
    ExitProcess(42);
}
