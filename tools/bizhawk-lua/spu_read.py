"""Lit l'objet son de melonDS (`melonDS::SPU`) dans la mémoire de BizHawk (EXP-057, palier 0).

Image : la puce son de la DS cache une partie de ses réglages (adresse de l'échantillon,
minuteur, boucle, longueur : registres en écriture seule). melonDS les garde tous dans son
objet `SPU`, avec l'état interne de chaque canal (position, dernier échantillon, ADPCM),
et ses réglages de sortie (10 bits ou non, fréquence de sortie, cadence du mélange).

Détail technique :
- même mécanique que gpu3d_read.py : bloc waterbox de melonDS lu par ReadProcessMemory,
  BizHawk arrêté pendant la lecture (le Lua nous appelle par os.execute, bloquant) ;
- disposition calculée à partir de src/SPU.h de la copie de melonDS de BizHawk 2.11.1
  (TASEmulators/melonDS, commit c055ed51), alignements x86-64 : `SPUChannel` fait 128 octets
  (InterpType 0, Num 4, Cnt 8, SrcAddr 12, TimerReload 16, LoopPos 20, Length 24, Volume 28,
  VolumeShift 29, Pan 30, KeyOn 31, Timer 32, Pos 36, PrevSample 40, CurSample 46,
  NoiseVal 48, ADPCMVal 52, ADPCMIndex 56, ADPCMValLoop 60, ADPCMIndexLoop 64,
  ADPCMCurByte 68, FIFO 72, FIFOReadPos 104 … FIFOLevel 116, NDS& 120) ; dans `SPU`, le
  tableau `Channels` commence en + 104 ;
- l'objet se retrouve par ses 16 canaux : `Num` = 0 à 15 tous les 128 octets, même pointeur
  `NDS` ; vérifié par `OutputSampleRate` (un double plausible) et `MixInterval` (704 ou 1024).

Usage : python -I spu_read.py   (écrit les lignes S et C sur la sortie standard)
  S;base;OutputSampleRate;OutputSkew;MixInterval;BlipTimer;Cnt;MasterVolume;Bias;
    ApplyBias;Degrade10Bit;Mute;OutputLastSamples
  C;n;InterpType;Cnt;SrcAddr;TimerReload;LoopPos;Length;Volume;VolumeShift;Pan;KeyOn;
    Timer;Pos;PrevSample;CurSample;NoiseVal;ADPCMVal;ADPCMIndex;ADPCMValLoop;
    ADPCMIndexLoop;ADPCMCurByte;FIFOLevel
"""
import os
import re
import struct
import sys

sys.dont_write_bytecode = True  # pas de __pycache__ dans tools/
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # -I n'ajoute pas ce dossier
from gpu3d_read import BLOCK_END, BLOCK_START, Process  # noqa: E402

CHANNEL_SIZE = 128
CHANNELS_AT = 104
# Num = 14 en + 4 d'un canal, Num = 15 en + 4 du suivant : motif rare, vérifié ensuite.
PATTERN = re.compile(rb"\x0e\x00\x00\x00.{124}\x0f\x00\x00\x00", re.DOTALL)


def check(mem, base):
    """Vrai si `base` est un objet SPU : 16 canaux numérotés, un seul NDS, réglages plausibles."""
    try:
        raw = mem.read(base, CHANNELS_AT + 16 * CHANNEL_SIZE)
    except OSError:
        return False
    nds = struct.unpack_from("<Q", raw, 24)[0]
    for n in range(16):
        at = CHANNELS_AT + n * CHANNEL_SIZE
        if struct.unpack_from("<I", raw, at + 4)[0] != n:
            return False
        if struct.unpack_from("<Q", raw, at + 120)[0] != nds:
            return False
    rate = struct.unpack_from("<d", raw, 8)[0]
    mix = struct.unpack_from("<I", raw, 76)[0]
    return 8000 <= rate <= 200000 and mix in (704, 1024)


def find(mem):
    found = []
    for start, end, _ in mem.regions(BLOCK_START, BLOCK_END):
        addr = start
        while addr < end:
            size = min(0x1000000, end - addr)
            try:
                data = mem.read(addr, size + 132)
            except OSError:
                data = mem.read(addr, size)
            for m in PATTERN.finditer(data):
                if m.start() >= size:
                    break
                # m.start() est en + 4 du canal 14
                base = addr + m.start() - 4 - 14 * CHANNEL_SIZE - CHANNELS_AT
                if check(mem, base):
                    found.append(base)
            addr += size
    return sorted(set(found))


def dump(mem, base, out):
    raw = mem.read(base, CHANNELS_AT + 16 * CHANNEL_SIZE)
    rate, skew = struct.unpack_from("<dd", raw, 8)
    blip_timer = struct.unpack_from("<i", raw, 48)[0]
    last = struct.unpack_from("<hh", raw, 72)
    mix = struct.unpack_from("<I", raw, 76)[0]
    cnt, master, bias = struct.unpack_from("<HBxH", raw, 88)
    apply_bias, degrade, mute = raw[94], raw[95], raw[96]
    out.write(f"S;{base:X};{rate};{skew};{mix};{blip_timer};{cnt:X};{master};{bias:X};"
              f"{apply_bias};{degrade};{mute};{last[0]},{last[1]}\n")
    for n in range(16):
        c = raw[CHANNELS_AT + n * CHANNEL_SIZE:][:CHANNEL_SIZE]
        interp, _num, ccnt, src, treload = struct.unpack_from("<IIIIH", c, 0)
        loop, length = struct.unpack_from("<II", c, 20)
        vol, vshift, pan, keyon = c[28], c[29], c[30], c[31]
        timer, pos = struct.unpack_from("<Ii", c, 32)
        prev = struct.unpack_from("<hhh", c, 40)
        cur, noise = struct.unpack_from("<hH", c, 46)
        aval, aidx, avall, aidxl = struct.unpack_from("<iiii", c, 52)
        abyte = c[68]
        level = struct.unpack_from("<I", c, 116)[0]
        out.write(f"C;{n};{interp};{ccnt:X};{src:X};{treload:X};{loop:X};{length:X};{vol};"
                  f"{vshift};{pan};{keyon};{timer:X};{pos};{','.join(map(str, prev))};{cur};"
                  f"{noise:X};{aval};{aidx};{avall};{aidxl};{abyte:X};{level}\n")


def main():
    # Sortie standard : le Lua la redirige vers son journal (cmd.exe tient déjà le fichier).
    out = sys.stdout
    mem = Process()
    bases = find(mem)
    out.write("#;candidats;" + ",".join(f"{b:X}" for b in bases) + "\n")
    if len(bases) != 1:
        out.write(f"ERREUR;{len(bases)} objets SPU vérifiés\n")
        return 1
    dump(mem, bases[0], out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
