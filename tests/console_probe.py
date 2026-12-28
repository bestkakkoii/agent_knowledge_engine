import ctypes
import os
import subprocess
import sys
import time
from ctypes import wintypes

MINIMUM_WINDOWS_BUILD = 26100
ERROR_INVALID_HANDLE = 6
ALLOC_CONSOLE_MODE_NO_WINDOW = 2
ALLOC_CONSOLE_RESULT_NEW_CONSOLE = 1
SW_HIDE = 0


class AllocConsoleOptions(ctypes.Structure):
    _fields_ = [("mode", ctypes.c_int), ("use_show_window", wintypes.BOOL), ("show", wintypes.WORD)]


if sys.platform == "win32":

    def main(mode: str, executable: str) -> int:
        build = sys.getwindowsversion().build
        if build < MINIMUM_WINDOWS_BUILD:
            print(
                f"Skipped Windows console {mode} probe on build {build}; "
                f"requires Windows 11 24H2 or Server 2025 (build {MINIMUM_WINDOWS_BUILD})",
                file=sys.stderr,
            )
            return 77
        console = ctypes.WinDLL("kernel32", use_last_error=True)
        assert console.FreeConsole(), "detach the probe before launching the child"
        processes = (wintypes.DWORD * 1)()
        assert console.GetConsoleProcessList(processes, len(processes)) == 0
        startup = subprocess.STARTUPINFO(
            dwFlags=subprocess.STARTF_USESHOWWINDOW,
            wShowWindow=SW_HIDE,
        )
        if mode == "detached":
            with subprocess.Popen(
                [executable, "harness-hook"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                startupinfo=startup,
            ) as child:
                try:
                    time.sleep(1)
                    assert child.poll() is None, "ake exited before its hook input was sent"
                    attached = console.AttachConsole(child.pid)
                    error = ctypes.get_last_error()
                    if attached:
                        console.FreeConsole()
                    assert not attached, "AttachConsole found a console on the piped ake child"
                    assert error == ERROR_INVALID_HANDLE, f"unexpected AttachConsole error {error}"
                    stdout, stderr = child.communicate(b"{}", timeout=20)
                    assert (child.returncode, stdout, stderr) == (0, b"", b"")
                finally:
                    if child.poll() is None:
                        child.kill()
            return 0

        assert mode == "shell", mode
        options = AllocConsoleOptions(ALLOC_CONSOLE_MODE_NO_WINDOW, True, SW_HIDE)
        result = ctypes.c_int()
        allocation = console.AllocConsoleWithOptions(ctypes.byref(options), ctypes.byref(result))
        assert (allocation, result.value) == (0, ALLOC_CONSOLE_RESULT_NEW_CONSOLE)
        try:
            assert console.GetConsoleProcessList(processes, len(processes)) > 0
            commands = '"%AKE_CONSOLE_PROBE_EXE%" harness-hook && "%AKE_CONSOLE_PROBE_EXE%" --help'
            command_line = f'cmd.exe /d /s /c "{commands} && echo shell-finished"'
            with subprocess.Popen(
                command_line,
                executable=os.environ["COMSPEC"],
                env={**os.environ, "AKE_CONSOLE_PROBE_EXE": executable},
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                startupinfo=startup,
            ) as shell:
                try:
                    try:
                        shell.wait(timeout=1)
                    except subprocess.TimeoutExpired:
                        pass
                    else:
                        raise AssertionError("the console shell did not wait for the piped hook")
                    stdout, stderr = shell.communicate(b"{", timeout=20)
                    assert shell.returncode == 0, (stdout, stderr)
                    assert b"shell-finished" in stdout and b"ake" in stdout, stdout
                    assert b"error code=" in stderr, stderr
                finally:
                    if shell.poll() is None:
                        shell.kill()
        finally:
            console.FreeConsole()
        return 0

    if __name__ == "__main__":
        raise SystemExit(main(*sys.argv[1:]))
