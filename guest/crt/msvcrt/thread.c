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
    WriteFile(error, message, strlen(message), &written, NULL);
    ExitProcess(255);
}

ThreadData *thread_data(void) {
    DWORD saved = GetLastError();
    ThreadData *data = (ThreadData *)TlsGetValue(data_index);
    if (data == NULL) {
        data = (ThreadData *)allocate(sizeof(ThreadData));
        if (data == NULL || !TlsSetValue(data_index, data)) {
            runtime_error("\r\nruntime error R6016\r\n- not enough space for thread data\r\n");
        }
        memset(data, 0, sizeof(ThreadData));
        data->seed = 1;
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
    void *data = TlsGetValue(data_index);
    if (data != NULL) {
        TlsSetValue(data_index, NULL);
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
    ThreadData *data = (ThreadData *)parameter;
    TlsSetValue(data_index, data);
    _endthreadex(data->start(data->argument));
    return 0;
}

/* スレッドのデータを先に確保し、CreateThread で作ったスレッドのハンドルを返す。失敗は 0 と errno。 */
HANDLE _beginthreadex(void *security, unsigned int stack, unsigned int(WINAPI *start)(void *), void *argument,
                      unsigned int flags, unsigned int *id) {
    ThreadData *data = (ThreadData *)allocate(sizeof(ThreadData));
    HANDLE thread;
    if (data == NULL) {
        set_errno(ENOMEM);
        return NULL;
    }
    memset(data, 0, sizeof(ThreadData));
    data->seed = 1;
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
