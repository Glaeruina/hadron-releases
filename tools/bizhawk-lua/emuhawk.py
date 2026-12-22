"""Lance BizHawk sans prendre la main au développeur (demandes du 2026-12-07 et du 2026-12-08).

Image : on ouvre une porte sans tirer la personne par la manche. Deux précautions :
1. Windows applique au tout premier affichage d'une fenêtre la consigne que lui donne le lanceur
   (STARTUPINFO) ; ici « montrer sans activer » (SW_SHOWNOACTIVATE) : la fenêtre paraît (sur
   l'écran de VS Code, mkconfig.py) sans passer devant.
2. Cela ne vaut que pour la première fenêtre : la console Lua et les outils externes s'ouvrent
   ensuite et passent, eux, au premier plan. Un garde surveille donc le démarrage : si une fenêtre
   de ce BizHawk prend le premier plan, il le rend aussitôt à la fenêtre où le développeur était.

Usage (depuis la racine du dépôt, à la place de « timeout <s> EmuHawk.exe … ») :
    python -I tools/bizhawk-lua/emuhawk.py <délai en secondes> <arguments d'EmuHawk…>
Rend le code de sortie de BizHawk, ou 124 (comme timeout) si le délai est dépassé : BizHawk est
alors arrêté. Chaque premier plan rendu est noté dans <dossier temporaire>/hadron-focus.log.
"""

import ctypes
import os
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

EMUHAWK = "C:/Emulators/BizHawk/EmuHawk.exe"
SW_SHOWNOACTIVATE = 4
# La durée du garde : le démarrage (fenêtre, console Lua, outils, sauvegarde d'état chargée).
GUARD_SECONDS = 45.0


def popen(args, **kwargs):
    """BizHawk lancé avec `args`, sa première fenêtre montrée sans être activée."""
    info = subprocess.STARTUPINFO()
    info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    info.wShowWindow = SW_SHOWNOACTIVATE
    return subprocess.Popen([EMUHAWK, *args], startupinfo=info, **kwargs)


def keep_focus(process, seconds):
    """Pendant `seconds`, rend le premier plan à la fenêtre d'avant si BizHawk le prend."""
    user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    user32.IsWindow.argtypes = [wintypes.HWND]
    user32.GetWindow.restype = wintypes.HWND
    user32.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    for check in (user32.IsWindowVisible, user32.IsIconic, user32.GetWindowTextLengthW):
        check.argtypes = [wintypes.HWND]

    def pid_of(window):
        owner = wintypes.DWORD()
        thread = user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        return owner.value, thread

    def usable(window):
        """Une vraie fenêtre d'une autre application : visible, titrée, pas réduite."""
        return bool(
            window
            and user32.IsWindow(window)
            and user32.IsWindowVisible(window)
            and not user32.IsIconic(window)
            and user32.GetWindowTextLengthW(window) > 0
            and pid_of(window)[0] != process.pid
        )

    def below(window):
        """Les fenêtres placées sous `window` à l'écran, de la plus proche à la plus lointaine."""
        for _ in range(200):
            window = user32.GetWindow(window, 2)  # GW_HWNDNEXT
            if not window:
                return
            yield window

    before = user32.GetForegroundWindow()
    end, noted = time.monotonic() + seconds, 0.0
    while time.monotonic() < end and process.poll() is None:
        front = user32.GetForegroundWindow()
        if front:
            owner, thread = pid_of(front)
            if owner != process.pid:
                before = front
            else:
                # Windows ne laisse changer le premier plan qu'à qui le tient : on s'attache le
                # temps de l'appel au fil de la fenêtre de BizHawk, qui le tient. La fenêtre
                # d'avant d'abord ; si elle ne se laisse pas reprendre (échec du 2026-12-08 :
                # 13 s sans la main), celles qui sont juste sous BizHawk à l'écran.
                me, done = kernel32.GetCurrentThreadId(), False
                user32.AttachThreadInput(me, thread, True)
                for target in [before, *below(front)]:
                    if usable(target) and user32.SetForegroundWindow(target):
                        done = True
                        break
                user32.AttachThreadInput(me, thread, False)
                if time.monotonic() - noted > 1.0:
                    noted = time.monotonic()
                    path = os.path.join(tempfile.gettempdir(), "hadron-focus.log")
                    with open(path, "a") as log:
                        log.write(f"{time.strftime('%H:%M:%S')} premier plan rendu : {done}\n")
        time.sleep(0.03)


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    limit = float(sys.argv[1])
    start = time.monotonic()
    process = popen(sys.argv[2:])
    keep_focus(process, min(GUARD_SECONDS, limit))
    try:
        return process.wait(timeout=max(0.0, limit - (time.monotonic() - start)))
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        return 124


if __name__ == "__main__":
    sys.exit(main())
