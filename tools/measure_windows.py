"""Release probes on a fresh Win32 desktop. This program never switches input desktops."""

import argparse
import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
import uuid
import math
import random


class Startup(C.Structure):
    _fields_ = [
        ("cb", W.DWORD),
        ("reserved", W.LPWSTR),
        ("desktop", W.LPWSTR),
        ("title", W.LPWSTR),
        *(
            (k, W.DWORD)
            for k in ("x", "y", "sx", "sy", "cols", "rows", "fill", "flags")
        ),
        ("show", W.WORD),
        ("cb2", W.WORD),
        ("reserved2", C.c_void_p),
        ("stdin", W.HANDLE),
        ("stdout", W.HANDLE),
        ("stderr", W.HANDLE),
    ]


class Proc(C.Structure):
    _fields_ = [
        ("process", W.HANDLE),
        ("thread", W.HANDLE),
        ("pid", W.DWORD),
        ("tid", W.DWORD),
    ]


class Memory(C.Structure):
    _fields_ = [
        ("cb", W.DWORD),
        ("faults", W.DWORD),
        *(
            (k, C.c_size_t)
            for k in (
                "peak",
                "working",
                "qpp",
                "qp",
                "qnp",
                "qn",
                "pagefile",
                "pagepeak",
                "private",
            )
        ),
    ]


kernel = C.WinDLL("kernel32", use_last_error=True)
ui = C.WinDLL("user32", use_last_error=True)
psapi = C.WinDLL("psapi", use_last_error=True)


def bind(dll, name, result, *args):
    call = getattr(dll, name)
    call.restype = result
    call.argtypes = args
    return call


create_desktop = bind(
    ui,
    "CreateDesktopW",
    W.HANDLE,
    W.LPCWSTR,
    W.LPCWSTR,
    C.c_void_p,
    W.DWORD,
    W.DWORD,
    C.c_void_p,
)
close_desktop = bind(ui, "CloseDesktop", W.BOOL, W.HANDLE)
callback = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
enum = bind(ui, "EnumDesktopWindows", W.BOOL, W.HANDLE, callback, W.LPARAM)
pid_for = bind(ui, "GetWindowThreadProcessId", W.DWORD, W.HWND, C.POINTER(W.DWORD))
title = bind(ui, "GetWindowTextW", C.c_int, W.HWND, W.LPWSTR, C.c_int)
visible = bind(ui, "IsWindowVisible", W.BOOL, W.HWND)
getrect = bind(ui, "GetClientRect", W.BOOL, W.HWND, C.POINTER(W.RECT))
post = bind(ui, "PostMessageW", W.BOOL, W.HWND, W.UINT, W.WPARAM, W.LPARAM)
send = bind(
    ui,
    "SendMessageTimeoutW",
    W.LPARAM,
    W.HWND,
    W.UINT,
    W.WPARAM,
    W.LPARAM,
    W.UINT,
    W.UINT,
    C.POINTER(C.c_size_t),
)
create = bind(
    kernel,
    "CreateProcessW",
    W.BOOL,
    W.LPCWSTR,
    W.LPWSTR,
    C.c_void_p,
    C.c_void_p,
    W.BOOL,
    W.DWORD,
    C.c_void_p,
    W.LPCWSTR,
    C.POINTER(Startup),
    C.POINTER(Proc),
)
wait = bind(kernel, "WaitForSingleObject", W.DWORD, W.HANDLE, W.DWORD)
terminate = bind(kernel, "TerminateProcess", W.BOOL, W.HANDLE, W.UINT)
close = bind(kernel, "CloseHandle", W.BOOL, W.HANDLE)
times = bind(
    kernel, "GetProcessTimes", W.BOOL, W.HANDLE, *([C.POINTER(C.c_uint64)] * 4)
)
meminfo = bind(
    psapi, "GetProcessMemoryInfo", W.BOOL, W.HANDLE, C.POINTER(Memory), W.DWORD
)


def windows_for(desktop, pid):
    results = []

    @callback
    def visit(hwnd, _):
        owner = W.DWORD()
        pid_for(hwnd, C.byref(owner))
        if owner.value == pid and visible(hwnd):
            name = C.create_unicode_buffer(256)
            title(hwnd, name, len(name))
            rect = W.RECT()
            getrect(hwnd, C.byref(rect))
            if rect.right > 300 and rect.bottom > 200:
                results.append((hwnd, name.value, rect.right, rect.bottom))
        return True

    enum(desktop, visit, 0)
    return results


def cpu(handle):
    parts = [C.c_uint64() for _ in range(4)]
    if not times(handle, *(C.byref(part) for part in parts)):
        raise C.WinError(C.get_last_error())
    return (parts[2].value + parts[3].value) * 1e-7


def memory(handle):
    info = Memory()
    info.cb = C.sizeof(info)
    if not meminfo(handle, C.byref(info), info.cb):
        raise C.WinError(C.get_last_error())
    return info.working / 1048576, info.private / 1048576


class Desktop:
    def __init__(self):
        self.name = "GlyphProbe-" + uuid.uuid4().hex
        self.handle = create_desktop(self.name, None, None, 0, 0x01FF, None)
        if not self.handle:
            raise C.WinError(C.get_last_error())

    def __enter__(self):
        return self

    def __exit__(self, *_):
        close_desktop(self.handle)


class Session:
    def __init__(self, exe, directory, args=(), extra=None, desktop=None):
        self.private = desktop or Desktop()
        self.owns_desktop = desktop is None
        self.name = self.private.name
        self.desktop = self.private.handle
        if not self.desktop:
            raise C.WinError(C.get_last_error())
        env = {
            **os.environ,
            "GLYPH_LIBRARY_PATH": str(directory / "library.json"),
            **(extra or {}),
        }
        block = C.create_unicode_buffer(
            "\0".join(
                k + "=" + v
                for k, v in sorted(env.items(), key=lambda pair: pair[0].upper())
            )
            + "\0\0"
        )
        start = Startup()
        start.cb = C.sizeof(start)
        start.desktop = "WinSta0\\" + self.name
        self.proc = Proc()
        cmd = C.create_unicode_buffer(
            subprocess.list2cmdline([str(exe), *map(str, args)])
        )
        self.start = time.perf_counter()
        stamp = C.c_int64()
        kernel.QueryPerformanceCounter(C.byref(stamp))
        self.start_qpc = stamp.value
        if not create(
            str(exe),
            cmd,
            None,
            None,
            False,
            0x400,
            block,
            str(exe.parent),
            C.byref(start),
            C.byref(self.proc),
        ):
            if self.owns_desktop:
                close_desktop(self.desktop)
            raise C.WinError(C.get_last_error())
        close(self.proc.thread)
        self.hwnd = None

    def find(self):
        while time.perf_counter() - self.start < 12:
            for hwnd, name, w, h in windows_for(self.desktop, self.proc.pid):
                if "Glyph" in name:
                    result = C.c_size_t()
                    if send(hwnd, 0, 0, 0, 2, 1500, C.byref(result)):
                        self.hwnd = hwnd
                        return (time.perf_counter() - self.start) * 1000
            if wait(self.proc.process, 0) == 0:
                raise RuntimeError("isolated Glyph exited before showing its window")
            time.sleep(0.002)
        raise RuntimeError("private Glyph window not found")

    def finish(self):
        if self.hwnd and wait(self.proc.process, 0) != 0:
            owner = W.DWORD()
            pid_for(self.hwnd, C.byref(owner))
            if owner.value == self.proc.pid:
                post(self.hwnd, 0x10, 0, 0)
        if wait(self.proc.process, 1300) != 0:
            terminate(self.proc.process, 0)
            wait(self.proc.process, 3000)
        close(self.proc.process)
        if self.owns_desktop:
            close_desktop(self.desktop)


frequency = C.c_int64()
kernel.QueryPerformanceFrequency(C.byref(frequency))
freq = frequency.value


def tick():
    value = C.c_int64()
    kernel.QueryPerformanceCounter(C.byref(value))
    return value.value


def ms(t):
    return t * 1000 / freq


def records(trace):
    if not trace.exists():
        return []
    rows = []
    for line in trace.read_text("ascii").splitlines():
        parts = line.split()
        if len(parts) == 3:
            rows.append((parts[0], int(parts[1]), int(parts[2])))
    return rows


def until(fn, seconds=10):
    end = time.perf_counter() + seconds
    while time.perf_counter() < end:
        value = fn()
        if value:
            return value
        time.sleep(0.002)
    raise TimeoutError("Timed out waiting for an isolated test event")


def quant(values):
    v = sorted(values)
    return {
        k: round(val, 2)
        for k, val in [
            ("min", v[0]),
            ("median", statistics.median(v)),
            ("p95", v[math.ceil(len(v) * 0.95) - 1]),
            ("max", v[-1]),
        ]
    }


def idle(app, sec):
    time.sleep(2)
    clock = time.perf_counter()
    a = cpu(app.proc.process)
    previous_time, previous_cpu = clock, a
    machine_windows = []
    for _ in range(5):
        time.sleep(sec / 5)
        now, used = time.perf_counter(), cpu(app.proc.process)
        machine_windows.append(
            round(
                100
                * (used - previous_cpu)
                / ((now - previous_time) * (os.cpu_count() or 1)),
                3,
            )
        )
        previous_time, previous_cpu = now, used
    working, private = memory(app.proc.process)
    return {
        "duration_s": sec,
        "machine_pct": round(
            100
            * (previous_cpu - a)
            / ((previous_time - clock) * (os.cpu_count() or 1)),
            3,
        ),
        "machine_pct_subwindows": machine_windows,
        "one_core_pct": round(
            (cpu(app.proc.process) - a) * 100 / (time.perf_counter() - clock), 3
        ),
        "working_set_MB": round(working * 1.048576, 2),
        "private_commit_MB": round(private * 1.048576, 2),
    }


def home(exe, directory, count, sec, desktop):
    trace = directory / "home.log"
    times = []
    phases = []
    entries = []
    for i in range(6):
        path = directory / f"Library sample {i + 1}.txt"
        path.write_text(
            ("A saved document with a preview and a title.\n" * 8), encoding="utf-8"
        )
        entries.append(
            {"path": str(path), "opened": int(time.time()) - i, "starred": i == 1}
        )
    (directory / "library.json").write_text(
        json.dumps({"entries": entries}), encoding="utf-8"
    )
    for i in range(count):
        trace.unlink(missing_ok=True)
        app = Session(
            exe, directory, extra={"GLYPH_PERF_FILE": str(trace)}, desktop=desktop
        )
        try:
            app.find()
            frame = until(
                lambda: next(
                    (t for k, t, _ in records(trace) if k == "home-frame"), None
                )
            )
            times.append(round(ms(frame - app.start_qpc), 2))
            phases.append(
                {
                    name: round(ms(stamp - app.start_qpc), 2)
                    for name, stamp, _ in reversed(records(trace))
                    if stamp <= frame
                }
            )
            if i == count - 1:
                resources = idle(app, sec)
                reopen = []
                for n in range(12):
                    repeated = directory / "activation.log"
                    repeated.unlink(missing_ok=True)
                    second = Session(
                        exe,
                        directory,
                        extra={"GLYPH_PERF_FILE": str(repeated)},
                        desktop=desktop,
                    )
                    try:
                        until(
                            lambda: any(
                                k == "reactivate" for k, _, _ in records(repeated)
                            ),
                            2,
                        )
                        result = C.c_size_t()
                        if not send(app.hwnd, 0, 0, 0, 2, 1000, C.byref(result)):
                            raise RuntimeError("Original window stopped responding")
                        reopen.append(ms(tick() - second.start_qpc))
                        if wait(second.proc.process, 2000) != 0:
                            raise RuntimeError(
                                "Second shortcut started a separate window"
                            )
                    finally:
                        second.finish()
        finally:
            app.finish()
    return {
        "first_ms": times[0],
        "repeat_ms": quant(times[1:]),
        "all_ms": times,
        "first_stages_ms": phases[0],
        "repeat_stage_medians_ms": {
            name: round(statistics.median(p[name] for p in phases[1:]), 2)
            for name in phases[0]
            if all(name in p for p in phases[1:])
        },
        "reuse_window_ms": quant(reopen),
        "idle": resources,
    }


client_screen = bind(ui, "ClientToScreen", W.BOOL, W.HWND, C.POINTER(W.POINT))


def editor(exe, directory, chars, sec):
    trace = directory / "editor.log"
    document = directory / "Typing sample.txt"
    document.write_text(
        "\n".join(
            "Glyph paragraph %d. A document with enough text for continuous scrolling."
            % i
            for i in range(200)
        ),
        encoding="utf-8",
    )
    app = Session(exe, directory, [document], {"GLYPH_PERF_FILE": str(trace)})
    try:
        app.find()

        def page_ready():
            rows = records(trace)
            first = next((t for k, t, _ in rows if k == "editor"), None)
            return first and next(
                (t for k, t, _ in rows if k == "frame" and t >= first), None
            )

        first = until(page_ready)
        resources = idle(app, sec)
        rng = random.Random(258)
        sent = []
        for i in range(chars):
            sent.append(tick())
            if not post(app.hwnd, 0x102, ord("a") + i % 26, 1):
                raise C.WinError()
            time.sleep(0.032 + rng.random() * 0.020)
        time.sleep(0.2)
        history = records(trace)
        typed = [t for kind, t, _ in history if kind == "char"]
        frames = [(t, r) for kind, t, r in history if kind == "frame"]
        if len(typed) != chars:
            raise RuntimeError(f"Delivered {len(typed)} of {chars} WM_CHAR messages")
        base = max(rev for t, rev in frames if t < typed[0])
        backlog = [
            next((t for t, rev in frames if t >= key and rev >= base + i + 1), None)
            for i, key in enumerate(typed)
        ]
        if not all(backlog):
            raise RuntimeError(
                f"Only {sum(v is not None for v in backlog)} inputs reached rendered revisions. Last frames {frames[-6:]}"
            )
        point = W.POINT(540, 395)
        client_screen(app.hwnd, C.byref(point))
        where = (point.x & 0xFFFF) | ((point.y & 0xFFFF) << 16)
        scroll_start = tick()
        count = 480
        for i in range(count):
            delta = -40 if i // 100 % 2 == 0 else 40
            post(app.hwnd, 0x20A, (delta & 0xFFFF) << 16, where)
            time.sleep(0.005)
        scroll_end = tick()
        time.sleep(0.12)
        scrolling = [
            t
            for k, t, _ in records(trace)
            if k == "frame" and scroll_start < t < scroll_end
        ]
        result = {
            "open_txt_to_content_ms": round(ms(first - app.start_qpc), 2),
            "idle": resources,
            "characters": len(typed),
            "post_to_frame_ms": quant([ms(f - s) for f, s in zip(backlog, sent)]),
            "dispatch_to_frame_ms": quant([ms(f - s) for f, s in zip(backlog, typed)]),
            "scroll_frames": len(scrolling),
            "scroll_seconds": round((scroll_end - scroll_start) / freq, 3),
        }
        if len(scrolling) > 1:
            result["render_fps"] = round(
                (len(scrolling) - 1) * freq / (scrolling[-1] - scrolling[0]), 1
            )
            result["frame_intervals_ms"] = quant(
                [ms(b - a) for a, b in zip(scrolling, scrolling[1:])]
            )
        return result
    finally:
        app.finish()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "exe", type=Path, help="Glyph release built with --features perf-probes"
    )
    parser.add_argument(
        "--editor-exe",
        type=Path,
        help="Standalone editor when benchmarking a separate library executable",
    )
    parser.add_argument(
        "--runs",
        type=int,
        default=25,
        help="Fresh library processes, including the first launch",
    )
    parser.add_argument(
        "--idle", type=float, default=20, help="Idle sampling duration, in seconds"
    )
    parser.add_argument(
        "--chars", type=int, default=160, help="Number of typing samples"
    )
    parser.add_argument(
        "--out", type=Path, help="Optional destination for the JSON results"
    )
    args = parser.parse_args()
    if (
        args.runs < 2
        or args.idle <= 0
        or args.chars < 1
        or not args.exe.is_file()
        or (args.editor_exe and not args.editor_exe.is_file())
    ):
        parser.error(
            "Supply an existing probe-enabled executable, at least two runs, and positive sample sizes."
        )
    executable = args.exe.resolve()
    with (
        tempfile.TemporaryDirectory(prefix="glyph-bench-") as temp,
        Desktop() as desktop,
    ):
        folder = Path(temp)
        report = {"home": home(executable, folder, args.runs, args.idle, desktop)}
        editor_path = args.editor_exe.resolve() if args.editor_exe else executable
        report["editor"] = editor(editor_path, folder, args.chars, args.idle)
    encoded = json.dumps(report, indent=2)
    print(encoded)
    if args.out:
        args.out.write_text(encoded + "\n", encoding="utf-8")
