"""公開されている倉庫番の全 3 面を Windows x86 で実行し、実機記録と比較する。"""

from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "target/games/sokoban"
GUEST = ROOT / "guest"
LLVM = Path(os.environ.get("SAKE_LLVM_BIN", ""))
REV = "7fe17fffca519adec0981d841f4df5410505ea45"
URL = f"https://raw.githubusercontent.com/openm1ke/C-games/{REV}/sokoban.c"
SOURCE_HASH = "a54e254a50a8c7dc951241e41ce90195c2c8872f60e95506ebe8ab6de1d2dbd3"
# Windows の msvcrt.dll で実行した全出力。カーソル制御・全手の盤面・改行も含む。
OUTPUT_HASH = "9d04d34db90ae0a17b77b589850204eee2a79b58e826163887f776366c2c37bc"
MOVES = [
    "addaswwaassdsddwdwwawaa",
    "sdwsddwaddwdsaaawasdsadwwdd",
    ("dwwwwdwwaaasaawasswdddwdddssawsssssdddwwaaddssawdwassaawwwwssaawaasaawdwwdddwddd"
     "ssawsssssddwasawwwwdddwwwasassassaawaasaawdwwdddwddddassawsssaawaasaawdwwdddwddd"
     "assssaawaasawwsdddsddssawdwwwwwaasaawaasddassdddsdsdwwwwssssddwasawwwdwwadssawdsddwasaw"),
]


def build(work, variant):
    def tool(name, *args):
        subprocess.run([LLVM / name, *args], cwd=work, check=True)

    work.mkdir(parents=True, exist_ok=True)
    path = WORK / "sokoban.c"
    if path.exists():
        source = path.read_bytes()
    else:
        with urlopen(URL, timeout=45) as response:
            source = response.read()
    if sha256(source).hexdigest() != SOURCE_HASH:
        raise ValueError("sokoban.c が固定した版と一致しない")
    (work / "sokoban.c").write_bytes(source)
    # 入力は端末でなくバイナリファイル。端末のエコーと行編集の設定だけ不要になる。
    # ゲームの原本には手を加えず、標準入出力と割り当ては sake の CRT に接続する。
    (work / "sys").mkdir(exist_ok=True)
    for header in ["stdio.h", "stdlib.h", "string.h", "unistd.h", "sys/ioctl.h"]:
        (work / header).write_bytes(b"")
    (work / "termios.h").write_text("""
struct termios {int c_lflag;};
#define STDIN_FILENO 0
#define ICANON 2
#define ECHO 8
#define TCSANOW 0
#define tcgetattr(fd, ptr) ((ptr)->c_lflag=0)
#define tcsetattr(fd, action, ptr) ((void)(ptr))
""")
    libraries = ["kernel32", "crt/msvcrt"]
    if variant == "console":
        platform = work / "platform.c"
        platform.write_text("""#include "win.h"
#include "crt.h"
#include "sokoban.c"

void entry(void) {
    if (!freopen("moves.txt", "rb", stdin)) ExitProcess(90);
    int result = main();
    if (fflush(stdout)) ExitProcess(91);
    ExitProcess(result);
}
""")
        sources = [platform]
    else:
        ci = Path(__file__).resolve().parent
        sources = [ci / "sokoban_window.c"]
        libraries.append("user32")
        if variant == "window":
            sources.append(ci / "sokoban_gdi.c")
            libraries += ["gdi32", "winmm"]
        elif variant == "directx":
            sources += [ci / "sokoban_ddraw.c", ci / "sokoban_dsound.c"]
            libraries += ["ddraw", "dsound"]
        else:
            raise ValueError(f"未知の倉庫番の版: {variant}")
    for library in libraries:
        tool("llvm-dlltool", "-m", "i386", "-k", "-d", GUEST / (library + ".def"),
             "-l", Path(library).name + ".lib")
    objects = []
    for src in sources:
        obj = src.stem + ".obj"
        tool("clang", "--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os",
             "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-stack-arg-probe",
             "-nostdinc", "-I.", "-I", GUEST, "-c", src, "-o", obj)
        objects.append(obj)
    tool("lld-link", "/machine:x86", "/subsystem:console", "/entry:entry", "/nodefaultlib",
         "/fixed:no", "/dynamicbase", "/Brepro", "/out:sokoban.exe",
         *objects, *(Path(name).name + ".lib" for name in libraries))


def frame_hash(screen):
    # Windows の文字出力を基準に、一画素 4 バイト (青・緑・赤・0) の期待値を作る。
    colors = {"#": "83735900", ".": "c5db6c00", "B": "54aaf000", "@": "dcf5ff00", " ": "33231500"}
    rows = [line for line in screen.splitlines() if not line.startswith("Level")]
    pixels = bytearray()
    for row in rows + [""] * (10 - len(rows)):
        pixels.extend(b"".join(bytes.fromhex(colors[c]) * 8 for c in row.ljust(12)) * 8)
    return sha256(pixels).hexdigest()


def check_time(value, previous):
    # 同じ仮想時刻に複数の画面・音声断片が届くことはある。
    now = int(value)
    if now < previous:
        raise ValueError(f"画面と音の時刻が逆行した: {previous} → {now}")
    return now


def check_window(boards, trace):
    # 最後の祝辞には入力待ちがない。各面の「次へ」では同じ位置で確認音が鳴る。
    screens = boards.strip().split("\n\n")[:-1]
    if len(screens) != sum(len(m) + 1 for m in MOVES):
        raise ValueError("入力待ちと盤面の数が違う")
    pcm = b"".join(b"\x00\xf8" if i & 8 else b"\x00\x08" for i in range(400))
    with trace.open(encoding="utf-8") as lines:
        events = (line.split() for line in lines if line.startswith(("frame ", "sound ")))
        hwnd = None
        last_time = 0
        for index, screen in enumerate(screens, 1):
            frame = next(events, [])
            if (len(frame) != 9 or frame[0] != "frame" or frame[2:6] != ["0", "0", "96", "80"]
                    or frame[7:] != ["30720", frame_hash(screen)]):
                raise ValueError(f"{index} 枚目の画面が異なる: {frame}")
            if hwnd is None:
                hwnd = frame[1]
            if frame[1] != hwnd or not re.fullmatch("[1-9][0-9]*", hwnd):
                raise ValueError(f"{index} 枚目のウィンドウが異なる: {frame}")
            last_time = check_time(frame[6], last_time)
            if "completed!" in screen:
                last_time = check_sound(events, pcm, last_time)
        if next(events, None) is not None:
            raise ValueError("クリア後に余分な画面または音がある")
    print(f"全 {len(screens)} 画面と {len(MOVES)} 回の確認音が一致", flush=True)


def check_sound(events, pcm, last_time):
    start = next(events, [])
    if start[:2] != ["sound", "open"] or start[3:] != ["8000", "1", "16"]:
        raise ValueError(f"確認音の開始が異なる: {start}")
    # 仮想時計の進み方によって一回に再生する長さが違う。各断片を同じ位置の PCM と照合する。
    offset = 0
    while offset < len(pcm):
        play = next(events, [])
        if len(play) != 6 or play[:3] != ["sound", "play", start[2]]:
            raise ValueError(f"確認音が途中で途切れた: {play}")
        last_time = check_time(play[3], last_time)
        size = int(play[4])
        part = pcm[offset:offset + size]
        if size <= 0 or size % 2 or size != len(part) or sha256(part).hexdigest() != play[5]:
            raise ValueError(f"確認音の PCM が異なる: {offset} + {size}")
        offset += size
    if next(events, []) != ["sound", "close", start[2]]:
        raise ValueError("確認音が正しく終わらなかった")
    return last_time


def play(work, variant):
    build(work, variant)
    # 面の末尾の空白はクリア後の「次へ」。終了操作は送らない。
    (work / "moves.txt").write_bytes("".join(m + " " for m in MOVES).encode())
    profiler = ROOT / "target/release" / ("sake-prof.exe" if os.name == "nt" else "sake-prof")
    for engine in ["reference", "baseline", "optimizing"]:
        trace = "game.trace"
        args = (["run", "sokoban.exe", "--steps", "50000000", "--record", trace]
                if engine == "reference" else ["replay", "sokoban.exe", trace, "--cross"])
        profile = f"{engine}.sakeprof"
        result = subprocess.run([profiler, *args, "--engine", engine, "-o", profile],
                                cwd=work, stdout=subprocess.PIPE, timeout=180, check=True)
        if engine == "reference":
            output = result.stdout
            (work / "game.out").write_bytes(output)
            if re.findall(rb"Level (\d+) completed!", output) != [b"1", b"2", b"3"]:
                raise ValueError("全 3 面の順次クリアを確認できない")
            if b"You have completed all levels!" not in output or sha256(output).hexdigest() != OUTPUT_HASH:
                raise ValueError("ゲーム終了または途中の盤面が Windows の記録と異なる")
            # 端末の制御文字を取り除き、画面ごとの記録も読める形で残す。
            text = re.sub(rb"\x1b\[\d+;\d+H", b"\n", output.replace(b"\x1b[2J", b"\n"))
            boards = re.sub(rb"\x1b\[[?\d;]*[a-zA-Z]", b"", text).strip() + b"\n"
            (work / "boards.txt").write_bytes(boards)
            if variant != "console":
                check_window(boards.decode("ascii"), work / trace)
        report = subprocess.check_output([profiler, "triage", profile], cwd=work)
        data = json.loads(report)
        if data["end"] != "Exited { code: 0, exception: None }":
            raise ValueError(f"{engine} が正常終了しなかった: {data['end']}")
        print(f"{variant} {engine}: {data['end']} / {data['steps']} 命令 / {data['us']} µs", flush=True)


if __name__ == "__main__":
    play(WORK, "console")
    play(WORK / "window", "window")
    play(WORK / "directx", "directx")
