/* headless のゲストが使う kernel32 の宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_WIN_H
#define SAKE_GUEST_WIN_H

typedef unsigned int DWORD;
typedef int BOOL;
typedef long LONG;
typedef long long LONGLONG;
typedef void *HANDLE;
typedef void *LPVOID;
typedef const char *LPCSTR;
typedef unsigned int SIZE_T;

#define WINAPI __stdcall
#define IMPORT __declspec(dllimport)

#define NULL ((void *)0)
#define TRUE 1
#define FALSE 0
#define INVALID_HANDLE_VALUE ((HANDLE)(unsigned int)0xFFFFFFFFu)
#define STD_OUTPUT_HANDLE ((DWORD)-11)
#define STD_ERROR_HANDLE ((DWORD)-12)
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define FILE_SHARE_READ 0x1u
#define FILE_SHARE_WRITE 0x2u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_RELEASE 0x8000u
#define PAGE_READWRITE 0x04u
#define INFINITE 0xFFFFFFFFu
#define WAIT_OBJECT_0 0

typedef DWORD(WINAPI *THREAD_START)(LPVOID);

IMPORT HANDLE WINAPI GetStdHandle(DWORD id);
IMPORT BOOL WINAPI WriteFile(HANDLE file, const void *buffer, DWORD len, DWORD *written, LPVOID overlapped);
IMPORT BOOL WINAPI ReadFile(HANDLE file, void *buffer, DWORD len, DWORD *read, LPVOID overlapped);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, LPVOID security, DWORD disposition,
                                 DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(LPVOID address, SIZE_T size, DWORD type);
IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, SIZE_T stack, THREAD_START start, LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT void WINAPI ExitThread(DWORD code);
IMPORT BOOL WINAPI SetConsoleCtrlHandler(LPVOID handler, BOOL add);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT void WINAPI ExitProcess(DWORD code);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT LPCSTR WINAPI GetCommandLineA(void);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT DWORD WINAPI GetEnvironmentVariableA(LPCSTR name, char *buffer, DWORD size);
IMPORT BOOL WINAPI SetEnvironmentVariableA(LPCSTR name, LPCSTR value);
IMPORT char *WINAPI GetEnvironmentStringsA(void);
IMPORT BOOL WINAPI FreeEnvironmentStringsA(char *block);
IMPORT DWORD WINAPI SetFilePointer(HANDLE file, LONG low, LONG *high, DWORD method);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);
IMPORT BOOL WINAPI GetFileSizeEx(HANDLE file, LONGLONG *size);
IMPORT DWORD WINAPI GetFileType(HANDLE file);
IMPORT DWORD WINAPI TlsAlloc(void);
IMPORT BOOL WINAPI TlsFree(DWORD index);
IMPORT LPVOID WINAPI TlsGetValue(DWORD index);
IMPORT BOOL WINAPI TlsSetValue(DWORD index, LPVOID value);

#endif
