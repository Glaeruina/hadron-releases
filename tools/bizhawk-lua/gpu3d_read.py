"""Lit la table des sommets et des polygones de la puce 3D dans la mémoire de BizHawk.

Image : la puce 3D de la DS ne laisse pas relire les sommets qu'elle a éclairés. Mais
BizHawk l'imite avec melonDS, qui garde tout dans un grand objet C++ (`melonDS::GPU3D`) :
sommets transformés, couleurs, polygones prêts à dessiner. Cet objet vit dans la mémoire du
processus EmuHawk.exe (le « bac à sable » waterbox, posé à une adresse fixe). On le retrouve
par un motif connu (la couleur des 4 lampes envoyée par CRA), puis on lit ses tables.

Pourquoi pas la zone Lua « Waterbox PageData » : elle ne contient qu'un octet d'état par page
de 4 Kio (136 529 octets pour 0x21551000 octets de mémoire), pas la mémoire elle-même.

Détail technique :
- le bloc mémoire waterbox de melonDS est annoncé par BizHawk au démarrage
  (`MemoryBlock created for address 36f00000000:36f21551000`) ; on le lit avec
  `ReadProcessMemory` (ctypes, Windows), BizHawk étant à l'arrêt pendant la lecture
  (le script Lua nous appelle par `os.execute`, ou nous écrit en mode serveur, et attend
  notre retour) ;
- disposition de `GPU3D`, `Vertex` et `Polygon` calculée à partir de `src/GPU3D.h` de la
  copie de melonDS utilisée par BizHawk 2.11.1 (TASEmulators/melonDS, commit c055ed51,
  2026-04-26), alignements x86-64 (System V) ; vérifiée à chaque lecture par les pointeurs
  `CurVertexRAM` / `CurPolygonRAM`, qui doivent viser l'une des deux moitiés des tables.

Usage :
  python -I gpu3d_read.py find  <journal>               cherche l'objet, écrit les candidats
  python -I gpu3d_read.py dump  <journal> <étiquette>   ajoute au journal un relevé complet
  python -I gpu3d_read.py head  <journal> <étiquette>   seulement les lignes F et L
  python -I gpu3d_read.py full  <journal> <étiquette> <dossier>
      (EXP-038, palier 3) le relevé de dump, puis une ligne R (registres du dessin 3D) et une
      ligne V (mémoire vidéo), et dans <dossier> : <étiquette>_tex.bin (4 emplacements de
      texture × 128 Kio, tels que la puce 3D les voit), <étiquette>_pal.bin (6 emplacements de
      palette de texture × 16 Kio ; au-delà, la puce lit 0), <étiquette>_banks.bin (banques
      brutes A à I bout à bout : 4 × 128, 64, 16, 16, 32, 16 Kio), et seulement s'ils diffèrent
      des emplacements reconstitués, <étiquette>_tex_flat.bin / _pal_flat.bin (copie à plat de
      melonDS, celle que son rendu a lue), <étiquette>_gpu.bin (l'objet GPU entier, brut, de
      son début à la fin de VRAMFlat_TexPal + 4 Kio, pour revérifier la disposition hors
      ligne) ; si l'objet GPU n'est pas retrouvé : <étiquette>_window.bin (16 Mio avant
      GPU3D, 4 Mio après). Voir vram() pour le format des lignes.
  pythonw -I gpu3d_read.py serve <dossier> <session>
      mode serveur (voir serve()) : un seul processus, sans console, lancé une fois par
      gpu3d.lua (variable GPU3D_SERVER), qui reçoit les demandes par des fichiers du dossier
      au lieu d'un lancement de Python (et d'une console) par relevé.
L'adresse trouvée est gardée dans traces/bizhawk/gpu3d_addr.txt (revérifiée à chaque fois),
celle de l'objet GPU dans traces/bizhawk/gpu_addr.txt.
"""

import ctypes
import ctypes.wintypes as wt
import os
import struct
import sys
import time
import traceback

ADDR_CACHE = r"C:\hadron\traces\bizhawk\gpu3d_addr.txt"
BLOCK_START = 0x36F00000000
BLOCK_END = 0x36F21551000
# Les couleurs des 4 lampes envoyées par CRA en combat (palier 1 d'EXP-038) : blanche, noire,
# blanche, blanche ; melonDS les garde en u8[4][3] (5 bits par composante).
PATTERN = bytes([31, 31, 31, 0, 0, 0, 31, 31, 31, 31, 31, 31])


# --- Disposition des membres (ordre de déclaration de GPU3D.h) ---------------------------

def layout(members):
    """Décalages des membres d'une structure C++ (alignement naturel, x86-64)."""
    offsets, pos, max_align = {}, 0, 1
    for name, size, count, align in members:
        pos = (pos + align - 1) // align * align
        offsets[name] = pos
        pos += size * count
        max_align = max(max_align, align)
    total = (pos + max_align - 1) // max_align * max_align
    return offsets, total


VERTEX_MEMBERS = [
    ("Position", 4, 4, 4), ("Color", 4, 3, 4), ("TexCoords", 2, 2, 2), ("Clipped", 1, 1, 1),
    ("FinalPosition", 4, 2, 4), ("FinalColor", 4, 3, 4), ("HiresPosition", 4, 2, 4),
]
VERTEX, VERTEX_SIZE = layout(VERTEX_MEMBERS)

POLYGON_MEMBERS = [
    ("Vertices", 8, 10, 8), ("NumVertices", 4, 1, 4), ("FinalZ", 4, 10, 4), ("FinalW", 4, 10, 4),
    ("WBuffer", 1, 1, 1), ("Attr", 4, 1, 4), ("TexParam", 4, 1, 4), ("TexPalette", 4, 1, 4),
    ("Degenerate", 1, 1, 1), ("FacingView", 1, 1, 1), ("Translucent", 1, 1, 1),
    ("IsShadowMask", 1, 1, 1), ("IsShadow", 1, 1, 1), ("Type", 4, 1, 4),
    ("VTop", 4, 1, 4), ("VBottom", 4, 1, 4), ("YTop", 4, 1, 4), ("YBottom", 4, 1, 4),
    ("XTop", 4, 1, 4), ("XBottom", 4, 1, 4), ("SortKey", 4, 1, 4),
]
POLYGON, POLYGON_SIZE = layout(POLYGON_MEMBERS)

U32 = (4, 1, 4)
GPU3D_MEMBERS = [
    ("NDS", 8, 1, 8), ("CurrentRenderer", 8, 1, 8), ("RenderXPos", 2, 1, 2),
    # FIFO<CmdFIFOEntry, N> : N entrées de 8 octets + 3 u32, taille arrondie à 8.
    ("CmdFIFO", 256 * 8 + 16, 1, 8), ("CmdPIPE", 4 * 8 + 16, 1, 8),
    ("CmdStallQueue", 64 * 8 + 16, 1, 8),
    ("ZeroDotWLimit", *U32), ("GXStat", *U32), ("ExecParams", 4, 32, 4), ("ExecParamCount", *U32),
    ("CycleCount", *U32), ("VertexPipeline", *U32), ("NormalPipeline", *U32),
    ("PolygonPipeline", *U32), ("VertexSlotCounter", *U32), ("VertexSlotsFree", *U32),
    ("NumPushPopCommands", *U32), ("NumTestCommands", *U32), ("MatrixMode", *U32),
    ("ProjMatrix", 4, 16, 4), ("PosMatrix", 4, 16, 4), ("VecMatrix", 4, 16, 4),
    ("TexMatrix", 4, 16, 4), ("ClipMatrix", 4, 16, 4), ("ClipMatrixDirty", 1, 1, 1),
    ("Viewport", 4, 6, 4), ("ProjMatrixStack", 4, 16, 4), ("PosMatrixStack", 4, 32 * 16, 4),
    ("VecMatrixStack", 4, 32 * 16, 4), ("TexMatrixStack", 4, 16, 4),
    ("ProjMatrixStackPointer", *U32), ("PosMatrixStackPointer", *U32),
    ("TexMatrixStackPointer", *U32),
    ("NumCommands", *U32), ("CurCommand", *U32), ("ParamCount", *U32), ("TotalParams", *U32),
    ("GeometryEnabled", 1, 1, 1), ("RenderingEnabled", 1, 1, 1),
    ("DispCnt", *U32), ("AlphaRefVal", 1, 1, 1), ("AlphaRef", 1, 1, 1),
    ("ToonTable", 2, 32, 2), ("EdgeTable", 2, 8, 2), ("FogColor", *U32), ("FogOffset", *U32),
    ("FogDensityTable", 1, 32, 1), ("ClearAttr1", *U32), ("ClearAttr2", *U32),
    ("RenderDispCnt", *U32), ("RenderAlphaRef", 1, 1, 1), ("RenderToonTable", 2, 32, 2),
    ("RenderEdgeTable", 2, 8, 2), ("RenderFogColor", *U32), ("RenderFogOffset", *U32),
    ("RenderFogShift", *U32), ("RenderFogDensityTable", 1, 34, 1),
    ("RenderClearAttr1", *U32), ("RenderClearAttr2", *U32),
    ("RenderFrameIdentical", 1, 1, 1), ("AbortFrame", 1, 1, 1), ("Timestamp", 8, 1, 8),
    ("PolygonMode", *U32), ("CurVertex", 2, 3, 2), ("VertexColor", 1, 3, 1),
    ("TexCoords", 2, 2, 2), ("RawTexCoords", 2, 2, 2), ("Normal", 2, 3, 2),
    ("LightDirection", 2, 12, 2), ("SpecRecip", 4, 4, 4), ("LightColor", 1, 12, 1),
    ("MatDiffuse", 1, 3, 1), ("MatAmbient", 1, 3, 1), ("MatSpecular", 1, 3, 1),
    ("MatEmission", 1, 3, 1), ("UseShininessTable", 1, 1, 1), ("ShininessTable", 1, 128, 1),
    ("PolygonAttr", *U32), ("CurPolygonAttr", *U32), ("TexParam", *U32), ("TexPalette", *U32),
    ("PosTestResult", 4, 4, 4), ("VecTestResult", 2, 3, 2),
    ("TempVertexBuffer", VERTEX_SIZE, 4, 4), ("VertexNum", *U32), ("VertexNumInPoly", *U32),
    ("NumConsecutivePolygons", *U32), ("LastStripPolygon", 8, 1, 8), ("NumOpaquePolygons", *U32),
    ("VertexRAM", VERTEX_SIZE, 6144 * 2, 4), ("PolygonRAM", POLYGON_SIZE, 2048 * 2, 8),
    ("CurVertexRAM", 8, 1, 8), ("CurPolygonRAM", 8, 1, 8), ("NumVertices", *U32),
    ("NumPolygons", *U32), ("CurRAMBank", *U32), ("RenderPolygonRAM", 8, 2048, 8),
    ("RenderNumPolygons", *U32), ("FlushRequest", *U32), ("FlushAttributes", *U32),
]
G, _ = layout(GPU3D_MEMBERS)
SPAN = G["FlushAttributes"] + 4  # octets lus d'un coup


# --- Lecture de la mémoire d'EmuHawk -----------------------------------------------------

k32 = ctypes.WinDLL("kernel32", use_last_error=True)


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ProcessID", wt.DWORD),
                ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wt.DWORD),
                ("cntThreads", wt.DWORD), ("th32ParentProcessID", wt.DWORD),
                ("pcPriClassBase", ctypes.c_long), ("dwFlags", wt.DWORD),
                ("szExeFile", ctypes.c_wchar * 260)]


class MEMORY_BASIC_INFORMATION(ctypes.Structure):
    _fields_ = [("BaseAddress", ctypes.c_uint64), ("AllocationBase", ctypes.c_uint64),
                ("AllocationProtect", wt.DWORD), ("PartitionId", wt.WORD),
                ("RegionSize", ctypes.c_uint64), ("State", wt.DWORD), ("Protect", wt.DWORD),
                ("Type", wt.DWORD)]


k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
k32.OpenProcess.restype = wt.HANDLE
k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_size_t,
                                  ctypes.POINTER(ctypes.c_size_t)]
k32.VirtualQueryEx.argtypes = [wt.HANDLE, ctypes.c_uint64,
                               ctypes.POINTER(MEMORY_BASIC_INFORMATION), ctypes.c_size_t]
k32.VirtualQueryEx.restype = ctypes.c_size_t
k32.GetExitCodeProcess.argtypes = [wt.HANDLE, ctypes.POINTER(wt.DWORD)]
STILL_ACTIVE = 259  # code de sortie « pas encore fini » rendu par GetExitCodeProcess


class PROCESS_BASIC_INFORMATION(ctypes.Structure):
    _fields_ = [("ExitStatus", ctypes.c_void_p), ("PebBaseAddress", ctypes.c_void_p),
                ("AffinityMask", ctypes.c_void_p), ("BasePriority", ctypes.c_void_p),
                ("UniqueProcessId", ctypes.c_void_p), ("InheritedFromUniqueProcessId",
                                                        ctypes.c_void_p)]


ntdll = ctypes.WinDLL("ntdll")
ntdll.NtQueryInformationProcess.argtypes = [wt.HANDLE, ctypes.c_ulong, ctypes.c_void_p,
                                            ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
ntdll.NtQueryInformationProcess.restype = ctypes.c_long


def command_line(pid):
    """La ligne de commande du processus `pid` (Windows 64 bits), "" si elle est illisible.

    Image : le système range, dans la mémoire de chaque processus, une fiche (le PEB) qui
    pointe vers ses paramètres de lancement, dont la ligne de commande. On lit la fiche, puis
    la ligne, avec ReadProcessMemory comme pour la puce 3D. Décalages de Windows 64 bits
    `[SOURCE Microsoft, winternl.h]` : PEB + 0x20 = ProcessParameters ; paramètres + 0x70 =
    CommandLine (UNICODE_STRING : longueur en octets sur 16 bits, puis l'adresse en + 0x08).
    """
    handle = k32.OpenProcess(0x0010 | 0x0400, False, pid)
    if not handle:
        return ""
    try:
        info = PROCESS_BASIC_INFORMATION()
        if ntdll.NtQueryInformationProcess(handle, 0, ctypes.byref(info), ctypes.sizeof(info),
                                           None) != 0:
            return ""

        def read(addr, size):
            buf = ctypes.create_string_buffer(size)
            got = ctypes.c_size_t(0)
            if not k32.ReadProcessMemory(handle, addr, buf, size, ctypes.byref(got)):
                return None
            return buf.raw[: got.value]

        peb = read(info.PebBaseAddress or 0, 0x28)
        if not peb or len(peb) < 0x28:
            return ""
        params = struct.unpack_from("<Q", peb, 0x20)[0]
        head = read(params + 0x70, 0x10)
        if not head or len(head) < 0x10:
            return ""
        length, address = struct.unpack_from("<H", head, 0)[0], struct.unpack_from("<Q", head, 8)[0]
        text = read(address, length)
        return text.decode("utf-16-le", "replace") if text else ""
    finally:
        k32.CloseHandle(handle)


def emuhawk_pid(match=None):
    """Le pid de l'EmuHawk à lire : le seul en marche, ou, avec `match` (plusieurs instances
    en parallèle, EXP-046), le seul dont la ligne de commande contient `match` (par exemple le
    nom du script `--lua=` propre à l'instance)."""
    snap = k32.CreateToolhelp32Snapshot(0x2, 0)
    entry = PROCESSENTRY32W()
    entry.dwSize = ctypes.sizeof(entry)
    pids = []
    ok = k32.Process32FirstW(snap, ctypes.byref(entry))
    while ok:
        if entry.szExeFile.lower() == "emuhawk.exe":
            pids.append(entry.th32ProcessID)
        ok = k32.Process32NextW(snap, ctypes.byref(entry))
    k32.CloseHandle(snap)
    if match:
        pids = [p for p in pids if match.lower() in command_line(p).lower()]
    if len(pids) != 1:
        raise SystemExit(f"EmuHawk.exe{f' ({match})' if match else ''} : "
                         f"{len(pids)} processus trouvés")
    return pids[0]


class Process:
    def __init__(self, match=None):
        self.handle = k32.OpenProcess(0x0010 | 0x0400, False, emuhawk_pid(match))
        if not self.handle:
            raise SystemExit(f"OpenProcess : erreur {ctypes.get_last_error()}")

    def read(self, addr, size):
        buf = ctypes.create_string_buffer(size)
        got = ctypes.c_size_t(0)
        if not k32.ReadProcessMemory(self.handle, addr, buf, size, ctypes.byref(got)):
            raise OSError(f"ReadProcessMemory {addr:X}+{size:X} : erreur {ctypes.get_last_error()}")
        return buf.raw[: got.value]

    def alive(self):
        """Vrai tant que le processus EmuHawk ouvert existe encore (pour le mode serveur)."""
        code = wt.DWORD(0)
        if not k32.GetExitCodeProcess(self.handle, ctypes.byref(code)):
            return False
        return code.value == STILL_ACTIVE

    def regions(self, start, end):
        """Régions engagées et lisibles entre start et end."""
        addr, mbi = start, MEMORY_BASIC_INFORMATION()
        while addr < end:
            if not k32.VirtualQueryEx(self.handle, addr, ctypes.byref(mbi), ctypes.sizeof(mbi)):
                break
            base, size = mbi.BaseAddress, mbi.RegionSize
            readable = mbi.State == 0x1000 and mbi.Protect not in (0, 0x01) and not (mbi.Protect & 0x100)
            if readable:
                yield max(base, start), min(base + size, end), mbi.Protect
            addr = base + size


# --- Recherche et vérification de l'objet ------------------------------------------------

def check(mem, base):
    """Vrai si `base` est bien le début d'un GPU3D : pointeurs vers ses propres tables."""
    try:
        cur_v, cur_p = struct.unpack_from("<QQ", mem.read(base + G["CurVertexRAM"], 16))
    except OSError:
        return False
    vram, pram = base + G["VertexRAM"], base + G["PolygonRAM"]
    return (cur_v in (vram, vram + 6144 * VERTEX_SIZE)
            and cur_p in (pram, pram + 2048 * POLYGON_SIZE)
            and (cur_v == vram) == (cur_p == pram))


def find(mem, out=None):
    found = []
    for start, end, prot in mem.regions(BLOCK_START, BLOCK_END):
        addr = start
        while addr < end:
            size = min(0x1000000, end - addr)
            try:
                data = mem.read(addr, size + len(PATTERN))
            except OSError:
                data = mem.read(addr, size)
            i = data.find(PATTERN)
            while 0 <= i < size:
                hit = addr + i
                base = hit - G["LightColor"]
                ok = check(mem, base)
                found.append((hit, base, ok))
                if out:
                    out.write(f"C;{hit:X};{base:X};{'oui' if ok else 'non'};prot {prot:X}\n")
                i = data.find(PATTERN, i + 1)
            addr += size
    return [base for _, base, ok in found if ok]


def locate(mem):
    try:
        with open(ADDR_CACHE) as f:
            base = int(f.read().strip(), 16)
        if check(mem, base):
            return base, "gardée"
    except (OSError, ValueError):
        pass
    bases = find(mem)
    if len(bases) != 1:
        raise SystemExit(f"GPU3D : {len(bases)} candidats vérifiés")
    os.makedirs(os.path.dirname(ADDR_CACHE), exist_ok=True)
    with open(ADDR_CACHE, "w") as f:
        f.write(f"{bases[0]:X}\n")
    return bases[0], "cherchée"


# --- Relevé ------------------------------------------------------------------------------

def dump(mem, out, tag, full=True):
    base, how = locate(mem)
    raw = mem.read(base, SPAN)

    def u32(name, k=0): return struct.unpack_from("<I", raw, G[name] + 4 * k)[0]
    def s32(name, k=0): return struct.unpack_from("<i", raw, G[name] + 4 * k)[0]
    def s16(name, k=0): return struct.unpack_from("<h", raw, G[name] + 2 * k)[0]
    def u8(name, k=0): return raw[G[name] + k]
    def ptr(name, k=0): return struct.unpack_from("<Q", raw, G[name] + 8 * k)[0]

    vram = base + G["VertexRAM"]
    pram = base + G["PolygonRAM"]
    bank = u32("CurRAMBank")
    n_render = u32("RenderNumPolygons")
    out.write(";".join(map(str, [
        "F", tag, f"{base:X}", how, bank, n_render, u32("NumPolygons"), u32("NumVertices"),
        u32("FlushAttributes"), f"{u32('DispCnt'):08X}", f"{u32('RenderDispCnt'):08X}",
        ",".join(str(u32("Viewport", k)) for k in range(6)), u32("PolygonMode")])) + "\n")
    lights = []
    for l in range(4):
        lights.append(",".join(str(s16("LightDirection", 3 * l + c)) for c in range(3)))
        lights.append(",".join(str(u8("LightColor", 3 * l + c)) for c in range(3)))
        lights.append(str(s32("SpecRecip", l)))
    mat = [",".join(str(u8(n, c)) for c in range(3))
           for n in ("MatDiffuse", "MatAmbient", "MatSpecular", "MatEmission")]
    shine = raw[G["ShininessTable"]: G["ShininessTable"] + 128]
    out.write(";".join(["L", tag] + lights + mat + [
        str(u8("UseShininessTable")), "zéros" if not any(shine) else shine.hex(),
        f"{u32('PolygonAttr'):08X}", f"{u32('CurPolygonAttr'):08X}",
        ",".join(str(u8("VertexColor", c)) for c in range(3)),
        ",".join(str(s16("Normal", c)) for c in range(3)),
        ",".join(str(s32("VecMatrix", k)) for k in range(16))]) + "\n")

    if not full:
        return base
    # Les deux moitiés des tables, lues d'un bloc.
    vbytes = mem.read(vram, 2 * 6144 * VERTEX_SIZE)
    pbytes = mem.read(pram, 2 * 2048 * POLYGON_SIZE)
    for i in range(n_render):
        p = ptr("RenderPolygonRAM", i)
        pi, rem = divmod(p - pram, POLYGON_SIZE)
        if rem or not 0 <= pi < 4096:
            out.write(f"Y;{tag};{i};pointeur hors table {p:X}\n")
            continue
        po = pi * POLYGON_SIZE

        def pu32(name): return struct.unpack_from("<I", pbytes, po + POLYGON[name])[0]
        def pb(name): return pbytes[po + POLYGON[name]]
        nv = pu32("NumVertices")
        out.write(";".join(map(str, [
            "Y", tag, i, pi % 2048, pi // 2048, f"{pu32('Attr'):08X}", f"{pu32('TexParam'):08X}",
            f"{pu32('TexPalette'):04X}", nv, pb("Translucent"), pb("FacingView"),
            pu32("Type"), pb("WBuffer"), pb("IsShadowMask"), pb("IsShadow")])) + "\n")
        for k in range(min(nv, 10)):
            vp = struct.unpack_from("<Q", pbytes, po + POLYGON["Vertices"] + 8 * k)[0]
            vi, vrem = divmod(vp - vram, VERTEX_SIZE)
            fz = struct.unpack_from("<i", pbytes, po + POLYGON["FinalZ"] + 4 * k)[0]
            fw = struct.unpack_from("<i", pbytes, po + POLYGON["FinalW"] + 4 * k)[0]
            if vrem or not 0 <= vi < 12288:
                out.write(f"W;{tag};{i};{k};pointeur hors table {vp:X}\n")
                continue
            vo = vi * VERTEX_SIZE
            pos = struct.unpack_from("<4i", vbytes, vo + VERTEX["Position"])
            col = struct.unpack_from("<3i", vbytes, vo + VERTEX["Color"])
            tex = struct.unpack_from("<2h", vbytes, vo + VERTEX["TexCoords"])
            clipped = vbytes[vo + VERTEX["Clipped"]]
            fpos = struct.unpack_from("<2i", vbytes, vo + VERTEX["FinalPosition"])
            fcol = struct.unpack_from("<3i", vbytes, vo + VERTEX["FinalColor"])
            hpos = struct.unpack_from("<2i", vbytes, vo + VERTEX["HiresPosition"])
            out.write(";".join(map(str, [
                "W", tag, i, k, vi % 6144, fpos[0], fpos[1], fz, fw,
                ",".join(str(c >> 12) for c in col), ",".join(f"{c & 0xFFF:X}" for c in col),
                ",".join(map(str, fcol)), tex[0], tex[1], clipped,
                ",".join(map(str, pos)), ",".join(map(str, hpos))])) + "\n")
    return base


# --- La mémoire vidéo (mode full, palier 3 d'EXP-038) ------------------------------------
#
# Image : la puce 3D ne lit pas les banques de mémoire vidéo (VRAM A à I) directement ; elle
# voit 4 « emplacements » de texture de 128 Kio et 6 emplacements de palette de 16 Kio, et le
# jeu choisit quelle banque va dans quel emplacement (registres VRAMCNT). melonDS garde les
# banques dans son objet `melonDS::GPU` (qui contient aussi l'objet GPU3D), plus une copie
# « à plat » des emplacements (VRAMFlat_Texture, VRAMFlat_TexPal) que le rendu logiciel
# rafraîchit au début de chaque dessin (ligne 215), pour les seuls morceaux marqués sales.
#
# Ce qu'on écrit, et pourquoi :
# - les emplacements RECONSTITUÉS à partir des banques et de leur affectation (VRAMMap_Texture,
#   VRAMMap_TexPal, comme ReadVRAM_Texture / ReadVRAM_TexPal : OU des banques affectées) :
#   lus directement dans l'état vivant, avec une disposition vérifiée par des pointeurs ;
# - la copie à plat de melonDS, comparée octet à octet : c'est ce que le rendu a vraiment lu
#   pour les polygones relevés (dessin à la ligne 215 de l'image N, relevé à la fin de
#   l'image N, ligne 262). Si les deux diffèrent (envoi en VRAM pendant le VBlank après la
#   ligne 215, par exemple), la copie à plat est écrite à part (_tex_flat.bin, _pal_flat.bin) ;
# - les 9 banques brutes, pour plus tard.
#
# Disposition de `GPU` (bh_GPU.h de la même copie de melonDS) jusqu'à VRAMMap_ARM7 ; ensuite
# viennent les pointeurs, GPU2D_A, GPU2D_B (taille non calculée), puis GPU3D. L'objet GPU est
# retrouvé par VRAMMask[9] (constantes 0x1FFFF… propres à chaque objet GPU) et vérifié par
# VRAM[9], qui doit viser ses propres banques, et par le pointeur NDS commun à GPU et GPU3D.
#
# Lignes écrites (champs séparés par « ; ») :
#   R;N;DISP3DCNT;DISP3DCNT du dessin;CLEAR_COLOR;CLEAR_DEPTH (+ décalage de l'image de fond);
#     les deux mêmes, du dessin;ALPHA_TEST_REF (registre);la même, en cours;la même, du dessin;
#     TOON_TABLE (32 × u16 hex);celle du dessin;EDGE_COLOR (8 × u16);celle du dessin;
#     FOG_COLOR;FOG_OFFSET;les deux, du dessin;décalage du brouillard du dessin;
#     FOG_TABLE (32 octets hex);celle du dessin (34 octets, bords compris);image identique
#     à la précédente (RenderFrameIdentical)
#   (« du dessin » = copies Render* de melonDS, verrouillées au VBlank et lues par le dessin
#   de la ligne 215 : ce sont celles du relevé.)
#   V;N;adresse GPU;gardée/cherchée;écart GPU3D − GPU (hex);VCount au relevé;VRAMCNT A à I
#     (hex);VRAMMap_Texture[4] (bits = banques A0…D3);VRAMMap_TexPal[8] (E4, F5, G6);
#     affectation conforme aux règles de VRAMCNT (oui/non);octets différents entre emplacements
#     de texture reconstitués et copie à plat (0, ou nombre et blocs de 512 octets);idem pour
#     les palettes (sur 128 Kio);fichiers écrits
# L'image de fond (DISP3DCNT bit 14) est dans les emplacements de texture 2 et 3 : _tex.bin.

GPU_ADDR_CACHE = r"C:\hadron\traces\bizhawk\gpu_addr.txt"
BANK_SIZES = [0x20000, 0x20000, 0x20000, 0x20000, 0x10000, 0x4000, 0x4000, 0x8000, 0x4000]
BANK_NAMES = "ABCDEFGHI"
MASKS = bytes(struct.pack("<9I", *[s - 1 for s in BANK_SIZES]))

GPU_MEMBERS = [
    ("NDS", 8, 1, 8), ("VCount", 2, 1, 2), ("TotalScanlines", 2, 1, 2), ("DispStat", 2, 2, 2),
    ("VRAMCNT", 1, 9, 1), ("VRAMSTAT", 1, 1, 1), ("Palette", 1, 2048, 8), ("OAM", 1, 2048, 8),
] + [(f"VRAM_{n}", 1, s, 8) for n, s in zip(BANK_NAMES, BANK_SIZES)] + [
    ("VRAM", 8, 9, 8), ("VRAMMask", 4, 9, 4), ("VRAMMap_LCDC", *U32),
    ("VRAMMap_ABG", 4, 32, 4), ("VRAMMap_AOBJ", 4, 16, 4), ("VRAMMap_BBG", 4, 8, 4),
    ("VRAMMap_BOBJ", 4, 8, 4), ("VRAMMap_ABGExtPal", 4, 4, 4), ("VRAMMap_AOBJExtPal", *U32),
    ("VRAMMap_BBGExtPal", 4, 4, 4), ("VRAMMap_BOBJExtPal", *U32), ("VRAMMap_Texture", 4, 4, 4),
    ("VRAMMap_TexPal", 4, 8, 4), ("VRAMMap_ARM7", 4, 2, 4),
]
GP, _ = layout(GPU_MEMBERS)
GPU_HEAD = GP["VRAMMap_ARM7"] + 8

# Après GPU3D (dont la taille finit par ScrolledLine[256]) : VRAMDirty[9]
# (NonStupidBitField<256> = 4 u64), 10 VRAMTrackingSet (u16 Mapping[n] + u32), les copies à plat.
_, GPU3D_SIZE = layout(GPU3D_MEMBERS + [("ScrolledLine", 4, 256, 4)])


def _tracking(n):
    return layout([("Mapping", 2, n, 2), ("BitsPerMapping", 4, 1, 4)])[1]


AFTER_GPU3D, _ = layout([
    ("VRAMDirty", 32, 9, 8),
    ("D_ABG", _tracking(32), 1, 4), ("D_AOBJ", _tracking(16), 1, 4), ("D_BBG", _tracking(8), 1, 4),
    ("D_BOBJ", _tracking(8), 1, 4), ("D_ABGExtPal", _tracking(4), 1, 4),
    ("D_BBGExtPal", _tracking(4), 1, 4), ("D_AOBJExtPal", _tracking(1), 1, 4),
    ("D_BOBJExtPal", _tracking(1), 1, 4), ("D_Texture", _tracking(4), 1, 4),
    ("D_TexPal", _tracking(8), 1, 4),
    ("Flat_ABG", 1, 512 * 1024, 1), ("Flat_BBG", 1, 128 * 1024, 1),
    ("Flat_AOBJ", 1, 256 * 1024, 1), ("Flat_BOBJ", 1, 128 * 1024, 1),
    ("Flat_ABGExtPal", 1, 32 * 1024, 2), ("Flat_BBGExtPal", 1, 32 * 1024, 2),
    ("Flat_AOBJExtPal", 1, 8 * 1024, 2), ("Flat_BOBJExtPal", 1, 8 * 1024, 2),
    ("Flat_Texture", 1, 512 * 1024, 8), ("Flat_TexPal", 1, 128 * 1024, 8),
])


def check_gpu(mem, gbase, g3d):
    """Vrai si `gbase` est un objet GPU : VRAM[9] vise ses banques, même NDS que GPU3D."""
    try:
        head = mem.read(gbase, GPU_HEAD)
        nds3d = struct.unpack("<Q", mem.read(g3d, 8))[0]
    except OSError:
        return False
    ptrs = struct.unpack_from("<9Q", head, GP["VRAM"])
    return (all(p == gbase + GP[f"VRAM_{n}"] for p, n in zip(ptrs, BANK_NAMES))
            and head[GP["VRAMMask"]: GP["VRAMMask"] + 36] == MASKS
            and struct.unpack_from("<Q", head, 0)[0] == nds3d and gbase < g3d)


def locate_gpu(mem, g3d):
    try:
        with open(GPU_ADDR_CACHE) as f:
            gbase = int(f.read().strip(), 16)
        if check_gpu(mem, gbase, g3d):
            return gbase, "gardée"
    except (OSError, ValueError):
        pass
    # Le GPU contient le GPU3D : on cherche les masques dans les 16 Mio qui précèdent.
    found = []
    for start, end, _ in mem.regions(max(BLOCK_START, g3d - 0x1000000), g3d):
        data = mem.read(start, end - start)
        i = data.find(MASKS)
        while i >= 0:
            gbase = start + i - GP["VRAMMask"]
            if check_gpu(mem, gbase, g3d):
                found.append(gbase)
            i = data.find(MASKS, i + 1)
    if len(found) != 1:
        raise LookupError(f"GPU : {len(found)} candidats vérifiés")
    with open(GPU_ADDR_CACHE, "w") as f:
        f.write(f"{found[0]:X}\n")
    return found[0], "cherchée"


def expected_maps(cnt):
    """VRAMMap_Texture[4] et VRAMMap_TexPal[8] attendus d'après VRAMCNT (règles de MapVRAM_*)."""
    tex, pal = [0] * 4, [0] * 8
    for b in range(7):
        c = cnt[b]
        if not c & 0x80:
            continue
        mst = c & (0x3 if b < 2 else 0x7)
        ofs = (c >> 3) & 0x3
        if mst != 3:
            continue
        if b < 4:
            tex[ofs] |= 1 << b
        elif b == 4:
            for s in range(4):
                pal[s] |= 1 << 4
        else:
            pal[(ofs & 1) + ((ofs & 2) << 1)] |= 1 << b
    return tex, pal


def diff_ranges(a, b, gran=0x200):
    """Nombre d'octets différents et blocs de 512 octets touchés (début-fin, en hex)."""
    n = sum(1 for x, y in zip(a, b) if x != y) if a != b else 0
    if not n:
        return "0"
    blocks = sorted({i // gran for i in range(len(a)) if a[i] != b[i]})
    spans, first, last = [], blocks[0], blocks[0]
    for k in blocks[1:] + [None]:
        if k is not None and k == last + 1:
            last = k
            continue
        spans.append(f"{first * gran:X}-{(last + 1) * gran - 1:X}")
        if k is not None:
            first = last = k
    return f"{n} ({','.join(spans[:20])}{',…' if len(spans) > 20 else ''})"


def raw_window(mem, path, start, end):
    """Secours : recopie brute de [start, end) (parties lisibles seulement, trous à zéro)."""
    with open(path, "wb") as f:
        pos = start
        for s, e, _ in mem.regions(start, end):
            if s > pos:
                f.write(bytes(s - pos))
            f.write(mem.read(s, e - s))
            pos = e
        if end > pos:
            f.write(bytes(end - pos))


def vram(mem, out, tag, g3d, folder):
    os.makedirs(folder, exist_ok=True)
    stem = os.path.join(folder, str(tag))
    try:
        gbase, how = locate_gpu(mem, g3d)
    except (LookupError, OSError) as err:
        # Un seul lancement permis : on garde de quoi chercher plus tard, sans BizHawk.
        start = max(BLOCK_START, g3d - 0x1000000)
        raw_window(mem, stem + "_window.bin", start, g3d + 0x400000)
        out.write(f"V;{tag};introuvable;{err};fenêtre {start:X} à {g3d + 0x400000:X};"
                  f"{tag}_window.bin\n")
        return
    end = g3d + GPU3D_SIZE + AFTER_GPU3D["Flat_TexPal"] + 0x20000
    # L'objet GPU entier, brut (≈ quelques Mio), pour vérifier la disposition hors ligne.
    raw_window(mem, stem + "_gpu.bin", gbase, end + 0x1000)
    head = mem.read(gbase, GPU_HEAD)
    banks = [mem.read(gbase + GP[f"VRAM_{n}"], s) for n, s in zip(BANK_NAMES, BANK_SIZES)]
    cnt = list(head[GP["VRAMCNT"]: GP["VRAMCNT"] + 9])
    vcount = struct.unpack_from("<H", head, GP["VCount"])[0]
    map_tex = list(struct.unpack_from("<4I", head, GP["VRAMMap_Texture"]))
    map_pal = list(struct.unpack_from("<8I", head, GP["VRAMMap_TexPal"]))
    exp_tex, exp_pal = expected_maps(cnt)

    # Emplacements vus par la puce 3D : OU des banques affectées (ReadVRAM_Texture / _TexPal).
    tex = bytearray(4 * 0x20000)
    for s in range(4):
        for b in range(4):
            if map_tex[s] & (1 << b):
                chunk = banks[b]
                tex[s * 0x20000:(s + 1) * 0x20000] = bytes(
                    x | y for x, y in zip(tex[s * 0x20000:(s + 1) * 0x20000], chunk))
    pal = bytearray(8 * 0x4000)
    for s in range(8):
        for b in (4, 5, 6):
            if map_pal[s] & (1 << b):
                o = (s * 0x4000) & (BANK_SIZES[b] - 1)
                chunk = banks[b][o:o + 0x4000]
                pal[s * 0x4000:(s + 1) * 0x4000] = bytes(
                    x | y for x, y in zip(pal[s * 0x4000:(s + 1) * 0x4000], chunk))

    # La copie à plat de melonDS, juste après GPU3D et les compteurs de saleté.
    flat_base = g3d + GPU3D_SIZE
    try:
        flat_tex = mem.read(flat_base + AFTER_GPU3D["Flat_Texture"], 0x80000)
        flat_pal = mem.read(flat_base + AFTER_GPU3D["Flat_TexPal"], 0x20000)
        d_tex, d_pal = diff_ranges(bytes(tex), flat_tex), diff_ranges(bytes(pal), flat_pal)
    except OSError as err:
        flat_tex = flat_pal = None
        d_tex = d_pal = f"illisible ({err})"

    files = [f"{tag}_tex.bin", f"{tag}_pal.bin", f"{tag}_banks.bin", f"{tag}_gpu.bin"]
    with open(stem + "_tex.bin", "wb") as f:
        f.write(tex)
    with open(stem + "_pal.bin", "wb") as f:
        f.write(pal[:6 * 0x4000])
    with open(stem + "_banks.bin", "wb") as f:
        for b in banks:
            f.write(b)
    if d_tex != "0" and flat_tex is not None:
        with open(stem + "_tex_flat.bin", "wb") as f:
            f.write(flat_tex)
        files.append(f"{tag}_tex_flat.bin")
    if d_pal != "0" and flat_pal is not None:
        with open(stem + "_pal_flat.bin", "wb") as f:
            f.write(flat_pal[:6 * 0x4000])
        files.append(f"{tag}_pal_flat.bin")
    out.write(";".join(map(str, [
        "V", tag, f"{gbase:X}", how, f"{g3d - gbase:X}", vcount,
        ",".join(f"{c:02X}" for c in cnt), ",".join(f"{m:X}" for m in map_tex),
        ",".join(f"{m:X}" for m in map_pal),
        "oui" if (exp_tex, exp_pal) == (map_tex, map_pal) else "non", d_tex, d_pal,
        ",".join(files)])) + "\n")


def registers(mem, out, tag, g3d):
    """Les registres du dessin 3D (en cours, et verrouillés au VBlank pour le dessin)."""
    raw = mem.read(g3d, SPAN)

    def u32(name): return struct.unpack_from("<I", raw, G[name])[0]
    def u16s(name, n): return ",".join(
        f"{v:04X}" for v in struct.unpack_from(f"<{n}H", raw, G[name]))
    def hexs(name, n): return raw[G[name]: G[name] + n].hex()
    out.write(";".join(map(str, [
        "R", tag, f"{u32('DispCnt'):08X}", f"{u32('RenderDispCnt'):08X}",
        f"{u32('ClearAttr1'):08X}", f"{u32('ClearAttr2'):08X}",
        f"{u32('RenderClearAttr1'):08X}", f"{u32('RenderClearAttr2'):08X}",
        raw[G["AlphaRefVal"]], raw[G["AlphaRef"]], raw[G["RenderAlphaRef"]],
        u16s("ToonTable", 32), u16s("RenderToonTable", 32),
        u16s("EdgeTable", 8), u16s("RenderEdgeTable", 8),
        f"{u32('FogColor'):08X}", u32("FogOffset"), f"{u32('RenderFogColor'):08X}",
        u32("RenderFogOffset"), u32("RenderFogShift"),
        hexs("FogDensityTable", 32), hexs("RenderFogDensityTable", 34),
        raw[G["RenderFrameIdentical"]]])) + "\n")


def run(mem, mode, path, tag=None, folder=None):
    """Un relevé dans le mode demandé, ajouté au journal `path` (commun à main et à serve)."""
    with open(path, "a", encoding="utf-8") as out:
        if mode == "full":
            g3d = dump(mem, out, tag, full=True)
            registers(mem, out, tag, g3d)
            vram(mem, out, tag, g3d, folder)
        elif mode == "find":
            out.write(f"#;disposition;Vertex {VERTEX_SIZE};Polygon {POLYGON_SIZE};"
                      + ";".join(f"{n} {G[n]}" for n in (
                          "LightDirection", "LightColor", "ShininessTable", "VertexRAM",
                          "PolygonRAM", "CurVertexRAM", "RenderPolygonRAM", "RenderNumPolygons"))
                      + "\n")
            bases = find(mem, out)
            out.write(f"#;vérifiés;{';'.join(f'{b:X}' for b in bases)}\n")
        else:
            dump(mem, out, tag, full=(mode == "dump"))


# --- Le mode serveur ---------------------------------------------------------------------
#
# Image : au lieu d'appeler un lecteur (et d'ouvrir une console) à chaque relevé, le script
# Lua laisse un mot dans une boîte aux lettres (request.txt) ; un lecteur unique, resté
# ouvert et caché, le lit, fait le relevé, puis répond par un autre mot (done.txt). Pendant
# ce temps, le Lua relit la réponse en boucle : l'émulateur reste arrêté, comme avec
# os.execute.
#
# Fichiers du dossier (une seule ligne chacun, champs séparés par « ; ») :
#   request.txt  numéro;session;mode;journal;étiquette;erreurs;dossier_vram;fin
#                écrit par le Lua ; numéro : entier qui change à chaque demande ; session :
#                celle passée au lancement du serveur ; mode : dump, head, find, full ou
#                quit (alors les champs suivants sont vides) ; dossier_vram vide si absent ;
#                « fin » : la ligne est complète (le Lua écrit le fichier en place, le
#                serveur peut le lire à moitié écrit : il l'ignore alors).
#   done.txt     numéro;session;ok  ou  numéro;session;erreur   écrit par le serveur
#                (fichier temporaire, puis os.replace : jamais lu à moitié).
#   state.txt    session;actif;pid  puis  session;arrêté;raison   écrit par le serveur.
# Le serveur n'agit que quand le numéro change (rien n'est effacé entre deux demandes).
# Sortie et exceptions d'une demande (traceback) sont ajoutées au fichier « erreurs »,
# comme le faisait la redirection « >> erreurs 2>&1 » de la ligne de commande.
#
# Il s'arrête : sur « quit » ; si une demande vient d'une session plus récente (un nouveau
# relevé a lancé son propre serveur sur le même dossier ; une demande d'une session plus
# ancienne, restée dans la boîte, est ignorée : voir older()) ; quand EmuHawk n'existe plus
# (vérifié chaque seconde) ; après 10 minutes sans demande. Si EmuHawk n'est pas trouvé
# au lancement, il répond « erreur » à la première demande (message dans son fichier
# d'erreurs) puis s'arrête, ou s'arrête seul au bout de 30 s sans demande.

REQUEST, DONE, STATE = "request.txt", "done.txt", "state.txt"
POLL = 0.002          # pause entre deux regards dans la boîte aux lettres (s)
ALIVE_EVERY = 1.0     # EmuHawk vit-il encore ? (s)
IDLE_LIMIT = 600.0    # arrêt après 10 minutes sans demande (s)
NO_EMU_LIMIT = 30.0   # sans EmuHawk au lancement : arrêt au bout de 30 s sans demande (s)


def read_request(path):
    """Les 7 champs de la demande, ou None si le fichier manque ou est incomplet."""
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            line = f.readline()
    except OSError:
        return None
    fields = line.rstrip("\r\n").split(";")
    if len(fields) != 8 or fields[-1] != "fin" or not fields[0].isdigit():
        return None
    return fields[:-1]


def write_atomic(path, text, patience=5.0):
    """Écrit `text` dans un fichier temporaire, puis le met à la place de `path`.

    os.replace échoue (PermissionError) si le Lua a justement `path` ouvert pour le relire :
    on réessaie, chaque milliseconde, pendant `patience` secondes au plus.
    """
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(text)
    limit = time.monotonic() + patience
    while True:
        try:
            os.replace(tmp, path)
            return
        except PermissionError:
            if time.monotonic() > limit:
                raise
            time.sleep(0.001)


def handle(mem, why, folder, mode, path, tag, err_path, vram_dir):
    """Une demande : vrai si le relevé s'est fini sans erreur."""
    try:
        err = open(err_path, "a", encoding="utf-8")
    except OSError:
        err = open(os.path.join(folder, "server.err"), "a", encoding="utf-8")
    with err:
        if mem is None:
            err.write(f"gpu3d_read serve : {why}\n")
            return False
        try:
            run(mem, mode, path, tag or None, vram_dir or None)
            return True
        except (Exception, SystemExit):
            # SystemExit : les messages « EmuHawk.exe : … », « GPU3D : … candidats » de dump.
            traceback.print_exc(file=err)
            return False


def older(who, session):
    """Vrai si la session `who` est plus ancienne que la nôtre.

    gpu3d.lua forme la session avec l'heure (os.time(), puis 6 chiffres au hasard) : un
    nombre plus petit vient d'un relevé d'avant (mot resté dans la boîte), un plus grand
    d'un relevé plus récent, qui a lancé son propre serveur : on lui laisse la place.
    """
    return who.isdigit() and session.isdigit() and int(who) < int(session)


def serve(folder, session, match=None):
    request_path = os.path.join(folder, REQUEST)
    done_path = os.path.join(folder, DONE)
    state_path = os.path.join(folder, STATE)

    def stop(reason):
        write_atomic(state_path, f"{session};arrêté;{reason}\n")
        return 0

    write_atomic(state_path, f"{session};actif;{os.getpid()}\n")
    try:
        mem, why = Process(match), None  # ouvert une fois, réutilisé pour toutes les demandes
    except SystemExit as err:
        mem, why = None, str(err)
    last, idle_since, checked = None, time.monotonic(), 0.0
    while True:
        now = time.monotonic()
        if mem is not None and now - checked >= ALIVE_EVERY:
            checked = now
            if not mem.alive():
                return stop("EmuHawk fermé")
        if now - idle_since > (IDLE_LIMIT if mem is not None else NO_EMU_LIMIT):
            return stop("aucune demande" if mem is not None else f"aucune demande ; {why}")
        req = read_request(request_path)
        if req is None or req[0] == last:
            time.sleep(POLL)
            continue
        number, who, mode, path, tag, err_path, vram_dir = req
        if who != session:
            if older(who, session):
                time.sleep(POLL)  # mot resté d'un relevé d'avant : pas pour nous
                continue
            return stop(f"demande d'une autre session ({who})")
        last = number
        # Quand le serveur s'arrête après une réponse, state.txt est écrit AVANT done.txt :
        # le Lua qui reçoit la réponse voit déjà « arrêté ».
        if mode == "quit":
            stop("quit")
            write_atomic(done_path, f"{number};{session};ok\n")
            return 0
        ok = handle(mem, why, folder, mode, path, tag, err_path, vram_dir)
        if mem is None:
            stop(why)
        write_atomic(done_path, f"{number};{session};{'ok' if ok else 'erreur'}\n")
        if mem is None:
            return 0
        idle_since = time.monotonic()


def main(argv):
    if argv[1] == "serve":
        try:
            # serve <dossier> <session> [mot à chercher dans la ligne de commande d'EmuHawk]
            return serve(argv[2], argv[3] if len(argv) > 3 else "",
                         argv[4] if len(argv) > 4 else None)
        except BaseException:
            # pythonw n'a pas de console : une panne du serveur lui-même va dans server.err.
            with open(os.path.join(argv[2], "server.err"), "a", encoding="utf-8") as f:
                traceback.print_exc(file=f)
            raise
    mem = Process()
    run(mem, argv[1], argv[2], argv[3] if len(argv) > 3 else None,
        argv[4] if len(argv) > 4 else None)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
