#include "internal.h"

/* ---- スレッドごとのデータ (errno・rand の種) ------------------------------------------------ */

/* Windows の msvcrt と同じく、スレッドごとのデータは初めて要るときに確保し、TlsAlloc の番号から
 * 指す。データを読むことは最後のエラーを変えない。 */

#define TLS_OUT_OF_INDEXES 0xFFFFFFFFu

static DWORD data_index = TLS_OUT_OF_INDEXES;

/* msvcrt の _amsg_exit と同じ: 標準エラーへ実行時のエラーを書き、終了コード 255 で終わる。 */
static void runtime_error(const char *message) {
    HANDLE error = GetStdHandle(STD_ERROR_HANDLE);
    DWORD written = 0;
    WriteFile(error, message, (DWORD)strlen(message), &written, NULL);
    ExitProcess(255);
}

/* 新しいスレッドのデータ (msvcrt の _initptd)。Windows の msvcrt は、マルチバイトの表とロケールの参照を
 * 数えるため MB_CP_LOCK と SETLOCALE_LOCK を順に取って外す (guest/locks.golden: 新しいスレッドは
 * 12 と 13 の錠を待つ)。確保できなければ NULL。 */
static ThreadData *new_data(void) {
    ThreadData *data = (ThreadData *)allocate(sizeof(ThreadData));
    if (data == NULL) {
        return NULL;
    }
    memset(data, 0, sizeof(ThreadData));
    data->seed = 1;
    lock_number(MB_CP_LOCK);
    unlock_number(MB_CP_LOCK);
    lock_number(SETLOCALE_LOCK);
    unlock_number(SETLOCALE_LOCK);
    return data;
}

ThreadData *thread_data(void) {
    DWORD saved = GetLastError();
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    if (data == NULL) {
        data = new_data();
        if (data == NULL || !TlsSetValue(data_index, data)) {
            runtime_error("\r\nruntime error R6016\r\n- not enough space for thread data\r\n");
        }
    }
    SetLastError(saved);
    return data;
}

int *_errno(void) {
    return &thread_data()->error;
}

void set_errno(int value) {
    thread_data()->error = value;
}

IMPORT void WINAPI OutputDebugStringA(const char *text);

/* 引数の誤り (msvcrt の _invalid_parameter): errno を error にし、デバッガへ文を出して戻る。最後のエラーは変えない。 */
void refuse(int error) {
    set_errno(error);
    OutputDebugStringA("Invalid parameter passed to C runtime function.\n");
}

void invalid_parameter(void) {
    refuse(EINVAL);
}

/* 線形合同法 (Windows の msvcrt と同じ係数)。種はスレッドごとで、初めは 1。 */
int rand(void) {
    ThreadData *data = thread_data();
    data->seed = data->seed * 214013u + 2531011u;
    return (int)((data->seed >> 16) & 0x7FFFu);
}

void srand(unsigned int seed) {
    thread_data()->seed = seed;
}

static int threads_start(void) {
    data_index = TlsAlloc();
    return data_index != TLS_OUT_OF_INDEXES;
}

/* 終わるスレッドのデータを解放する。 */
static void thread_ends(void) {
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    if (data != NULL) {
        TlsSetValue(data_index, NULL);
        free(data->message);
        free(data->wide_message);
        free(data);
    }
}

static void threads_end(void) {
    thread_ends();
    TlsFree(data_index);
}

/* ---- スレッドの作成 (_beginthreadex・_endthreadex) ------------------------------------------- */

void _endthreadex(unsigned int code) {
    thread_ends();
    ExitThread(code);
}

/* msvcrt の _threadstartex: 作る前に確保したスレッドのデータを結び、開始関数の値で _endthreadex する。 */
static DWORD WINAPI thread_start(LPVOID parameter) {
    ThreadData *given = (ThreadData *)parameter;
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    /* DLL_THREAD_ATTACH が先にデータを作っていれば、そちらへ開始関数を移す (msvcrt の _threadstartex)。 */
    if (data == NULL) {
        data = given;
        TlsSetValue(data_index, data);
    } else {
        data->start = given->start;
        data->argument = given->argument;
        free(given);
    }
    _endthreadex(data->start(data->argument));
    return 0;
}

/* スレッドのデータを先に確保し、CreateThread で作ったスレッドのハンドルを返す。失敗は 0 と errno。 */
HANDLE _beginthreadex(void *security, unsigned int stack, unsigned int(WINAPI *start)(void *), void *argument,
                      unsigned int flags, unsigned int *id) {
    ThreadData *data;
    HANDLE thread;
    if (start == NULL) {
        invalid_parameter();
        return (HANDLE)-1;
    }
    data = new_data();
    if (data == NULL) {
        set_errno(ENOMEM);
        return NULL;
    }
    data->start = start;
    data->argument = argument;
    thread = CreateThread(security, stack, thread_start, data, flags, (DWORD *)id);
    if (thread == NULL) {
        DWORD os = GetLastError();
        free(data);
        if (os != 0) {
            map_os_error(os);
        }
        return NULL;
    }
    return thread;
}

/* ---- スレッドの作成 (_beginthread・_endthread) ----------------------------------------------- */

#define CREATE_SUSPENDED 0x4u

IMPORT DWORD WINAPI ResumeThread(HANDLE thread);

/* _beginthread で作ったスレッドはハンドルも閉じて終わる (msvcrt の _endthread)。終了コードは 0。 */
void _endthread(void) {
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    if (data != NULL && data->handle != NULL) {
        CloseHandle(data->handle);
    }
    thread_ends();
    ExitThread(0);
}

/* msvcrt の _threadstart: 作る前に確保したスレッドのデータを結び、開始関数が戻れば _endthread する。 */
static DWORD WINAPI plain_thread_start(LPVOID parameter) {
    ThreadData *given = (ThreadData *)parameter;
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    if (data == NULL) {
        data = given;
        TlsSetValue(data_index, data);
    } else {
        data->plain_start = given->plain_start;
        data->argument = given->argument;
        data->handle = given->handle;
        free(given);
    }
    data->plain_start(data->argument);
    _endthread();
    return 0;
}

/* 止めたまま作ってハンドルを控えてから走らせ、そのハンドルを返す。失敗は -1 と errno。 */
HANDLE _beginthread(void (*start)(void *), unsigned int stack, void *argument) {
    ThreadData *data;
    HANDLE thread;
    DWORD os;
    if (start == NULL) {
        invalid_parameter();
        return (HANDLE)-1;
    }
    data = new_data();
    if (data == NULL) {
        set_errno(ENOMEM);
        return (HANDLE)-1;
    }
    data->plain_start = start;
    data->argument = argument;
    thread = CreateThread(NULL, stack, plain_thread_start, data, CREATE_SUSPENDED, NULL);
    if (thread != NULL) {
        data->handle = thread;
        if (ResumeThread(thread) != (DWORD)-1) {
            return thread;
        }
    }
    os = GetLastError();
    free(data);
    if (os != 0) {
        map_os_error(os);
    }
    return (HANDLE)-1;
}
