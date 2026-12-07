# Ouvre l'interface cds dans un vrai pseudo-terminal Windows (ConPTY, celui de Windows Terminal),
# comme un utilisateur : on tape « cds » dans cmd.exe. Vérifie que l'interface s'affiche, puis
# qu'elle se ferme avec q. Affiche ce que le terminal a reçu, pour comprendre un échec.
# Usage : python test-tui-conpty.py <dossier contenant cds.exe>
import os
import re
import sys
import threading
import time

from winpty import PtyProcess

# Le journal de la CI n'est pas en UTF-8 par défaut (cp1252) : cds dessine ●, ─, etc.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
folder = sys.argv[1]
out = []


def reader(proc):
    while True:
        try:
            out.append(proc.read(4096))
        except EOFError:
            return
        except Exception as e:  # noqa: BLE001 : fin du processus, quelle qu'en soit la forme
            out.append(f"\n[read stopped: {e!r}]")
            return


def text():
    # Séquences d'échappement retirées : on cherche du texte.
    return re.sub(r"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[()][0-9A-Za-z]|\x1b[=>]", "", "".join(out))


def wait_for(predicate, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if predicate():
            return True
        time.sleep(0.2)
    return False


env_path = folder + ";" + os.environ["PATH"]
env = dict(os.environ, PATH=env_path)
proc = PtyProcess.spawn("cmd.exe /d", dimensions=(40, 120), env=env)
threading.Thread(target=reader, args=(proc,), daemon=True).start()
time.sleep(1.5)
# D'abord « cds --version » : la sortie va au terminal (pas à un tube), comme chez l'utilisateur.
proc.write("cds --version\r\necho EXIT=%ERRORLEVEL%\r\n")
wait_for(lambda: re.search(r"^EXIT=-?\d+", text(), re.M) is not None, 15)
version = re.search(r"^cds \d+\.\d+\.\d+", text(), re.M)
code = re.search(r"^EXIT=(-?\d+)", text(), re.M)
print(f"cds --version in the terminal: {version.group(0) if version else 'nothing'}, exit code {code.group(1) if code else '?'}")
if not version or not code or code.group(1) != "0":
    print(text()[-2000:])
    proc.terminate(force=True)
    sys.exit(1)
start = time.time()
proc.write("cds\r\n")
shown = wait_for(lambda: "Dashboard" in text() or "Tableau de bord" in text(), 20)
print(f"interface shown: {shown} (after {time.time() - start:.1f} s)")
print("---- terminal output (escape sequences removed, last 3000 characters) ----")
print(text()[-3000:])
print("---- end ----")
if not shown:
    proc.terminate(force=True)
    sys.exit(1)
# q ferme (une question peut s'afficher : réglages non enregistrés, alors q encore). Fermé quand
# cmd.exe répond de nouveau à une commande.
def closed_now():
    proc.write("echo CDS_CLOSED\r\n")
    return wait_for(lambda: re.search(r"^CDS_CLOSED\s*$", text(), re.M) is not None, 3)


proc.write("q")
time.sleep(1.5)
closed = closed_now()
if not closed:
    proc.write("\x1b")  # efface ce qui a été tapé dans cds, puis q
    proc.write("q")
    time.sleep(1.5)
    closed = closed_now()
proc.write("exit\r\n")
time.sleep(1.0)
print(f"closed with q: {closed}")
print(text()[-600:])
sys.exit(0 if closed else 1)
