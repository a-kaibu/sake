/*
 * 最初の縦断シナリオ: メモリを確保し、小さなファイルを読み、ファイルを書いて読み戻し、待機し、終了する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 * 出力には、実行のたびに変わる値 (アドレス、ハンドルの数値、スレッド ID) を含めない。
 */
#include "out.h"

/* 別のスレッドが書く結果。出力はそのスレッドの終了を待ってから主スレッドが書く。 */
static volatile DWORD worker_set;

static DWORD WINAPI worker(LPVOID parameter) {
    HANDLE event = (HANDLE)parameter;
    worker_set = (DWORD)SetEvent(event);
    return 7;
}

void entry(void) {
    unsigned char *memory;
    HANDLE file, missing, written, event, thread;
    DWORD count, code, sum, i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("headless: start\r\n");

    /* メモリ: 確保した領域は 0 で埋まっていて、読み書きできる。 */
    memory = (unsigned char *)VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    line("alloc.ok", memory != NULL);
    line("alloc.aligned", ((DWORD)memory & 0xFFFFu) == 0);
    sum = 0;
    for (i = 0; i < 0x10000; i++) {
        sum += memory[i];
    }
    line("alloc.zero", sum == 0);
    for (i = 0; i < 0x10000; i++) {
        memory[i] = (unsigned char)(i * 7u + 3u);
    }
    sum = 0;
    for (i = 0; i < 0x10000; i++) {
        sum = sum * 31u + memory[i];
    }
    line("alloc.pattern", sum);

    /* ファイル: 存在しないものは開けず、存在するものは内容と長さが読める。 */
    SetLastError(0);
    missing = CreateFileA("missing.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    line("open.missing.invalid", missing == INVALID_HANDLE_VALUE);
    line("open.missing.error", GetLastError());

    file = CreateFileA("data.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    line("open.ok", file != INVALID_HANDLE_VALUE);
    count = 0xdeadbeefu;
    line("read.ok", (DWORD)ReadFile(file, memory, 8, &count, NULL));
    line("read.count", count);
    memory[count] = 0;
    put("read.text=");
    put((const char *)memory);
    put("\r\n");
    count = 0xdeadbeefu;
    line("read.rest.ok", (DWORD)ReadFile(file, memory, 0x1000, &count, NULL));
    line("read.rest.count", count);
    memory[count] = 0;
    put("read.rest.text=");
    put((const char *)memory);
    put("\r\n");
    count = 0xdeadbeefu;
    line("read.eof.ok", (DWORD)ReadFile(file, memory, 16, &count, NULL));
    line("read.eof.count", count);

    /* 書き込み: 新しく作ったファイルへ書いた内容は、開き直すと読める。 */
    written = CreateFileA("written.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    line("write.open.ok", written != INVALID_HANDLE_VALUE);
    count = 0xdeadbeefu;
    line("write.ok", (DWORD)WriteFile(written, "sake-wrote-this-file", 20, &count, NULL));
    line("write.count", count);
    line("write.close", (DWORD)CloseHandle(written));
    written = CreateFileA("written.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    line("write.reopen.ok", written != INVALID_HANDLE_VALUE);
    count = 0xdeadbeefu;
    line("write.read.ok", (DWORD)ReadFile(written, memory, 0x100, &count, NULL));
    line("write.read.count", count);
    memory[count] = 0;
    put("write.read.text=");
    put((const char *)memory);
    put("\r\n");
    line("write.reopen.close", (DWORD)CloseHandle(written));

    /* 待機: 期限つきの待機は時間切れになり、別のスレッドの通知で解除される。 */
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    line("event.ok", event != NULL);
    line("wait.timeout", WaitForSingleObject(event, 10));
    worker_set = 0xdeadbeefu;
    thread = CreateThread(NULL, 0, worker, event, 0, NULL);
    code = WaitForSingleObject(event, INFINITE);
    line("thread.ok", thread != NULL);
    line("wait.event", code);
    line("wait.thread", WaitForSingleObject(thread, INFINITE));
    line("worker.set", worker_set);
    code = 0;
    line("thread.code.ok", (DWORD)GetExitCodeThread(thread, &code));
    line("thread.code", code);
    line("wait.event.again", WaitForSingleObject(event, 0));

    /* 後始末: 閉じたハンドルは使えない。 */
    line("close.thread", (DWORD)CloseHandle(thread));
    line("close.event", (DWORD)CloseHandle(event));
    line("close.file", (DWORD)CloseHandle(file));
    SetLastError(0);
    line("close.again", (DWORD)CloseHandle(file));
    line("close.again.error", GetLastError());
    line("free.ok", (DWORD)VirtualFree(memory, 0, MEM_RELEASE));

    put("headless: done\r\n");
    ExitProcess(42);
}
