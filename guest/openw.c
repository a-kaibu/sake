/*
 * 名前で開くイベントと写像 (OpenEventW・OpenFileMappingW): 無い名前・別の種類の名前・大文字と小文字・Local\・NULL と空の名前。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI CreateEventW(void *security, BOOL manual, BOOL initial, const WCHAR *name);
IMPORT HANDLE WINAPI OpenEventW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, const WCHAR *name);
IMPORT HANDLE WINAPI OpenFileMappingW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT void *WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT BOOL WINAPI UnmapViewOfFile(const void *view);

#define SENTINEL 0x1234u
#define EVENT_ALL 0x1F0003u
#define MAP_WRITE 2u
#define MAP_READ 4u

static void tell(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line(" error", error);
    SetLastError(SENTINEL);
}

static HANDLE opened(const char *name, HANDLE handle) {
    tell(name, handle != NULL);
    return handle;
}

static void names(void) {
    HANDLE event;
    HANDLE section;
    HANDLE again;
    static char *view;
    static char *read;
    SetLastError(SENTINEL);
    opened("event.missing", OpenEventW(EVENT_ALL, FALSE, L"sake-missing"));
    event = opened("event.create", CreateEventW(NULL, TRUE, FALSE, L"sake-event"));
    again = opened("event.open", OpenEventW(EVENT_ALL, FALSE, L"sake-event"));
    SetEvent(again);
    SetLastError(SENTINEL);
    tell("event.same", WaitForSingleObject(event, 0));
    CloseHandle(again);
    SetLastError(SENTINEL);
    opened("event.null", OpenEventW(EVENT_ALL, FALSE, NULL));
    opened("event.empty", OpenEventW(EVENT_ALL, FALSE, L""));
    opened("event.case", OpenEventW(EVENT_ALL, FALSE, L"SAKE-event"));
    again = opened("event.local", OpenEventW(EVENT_ALL, FALSE, L"Local\\sake-event"));
    CloseHandle(again);
    SetLastError(SENTINEL);
    opened("section.kind", OpenFileMappingW(MAP_WRITE, FALSE, L"sake-event"));
    opened("section.missing", OpenFileMappingW(MAP_WRITE, FALSE, L"sake-missing"));
    section = opened("section.create", CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, 4, 0, 0x3000, L"sake-section"));
    opened("event.kind", OpenEventW(EVENT_ALL, FALSE, L"sake-section"));
    again = opened("section.open", OpenFileMappingW(MAP_READ, FALSE, L"sake-section"));
    opened("section.null", OpenFileMappingW(MAP_READ, FALSE, NULL));
    opened("section.empty", OpenFileMappingW(MAP_READ, FALSE, L""));
    view = (char *)MapViewOfFile(section, MAP_WRITE, 0, 0, 0);
    read = (char *)MapViewOfFile(again, MAP_READ, 0, 0, 0);
    view[5] = 'v';
    SetLastError(SENTINEL);
    tell("section.shared", (DWORD)read[5]);
    tell("section.refused", MapViewOfFile(again, MAP_WRITE, 0, 0, 0) != NULL);
    UnmapViewOfFile(read);
    UnmapViewOfFile(view);
    CloseHandle(again);
    CloseHandle(section);
    CloseHandle(event);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names();
    ExitProcess(42);
}
