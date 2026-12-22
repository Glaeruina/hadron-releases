// Les guets du son, en C# (EXP-057, palier 4, demande du développeur : des relevés plus
// rapides) : les mêmes lignes que sound_hooks.lua, driver_hooks.lua et nns_hooks.lua (préfixes
// s, a, n ; formats décrits en tête de ces trois scripts), dans le même ordre.
//
// Image : les trois micros du son (le jeu, NitroSystem, le pilote de l'ARM7) posés directement
// dans BizHawk, sans passer par Lua à chaque déclenchement. Le script Lua du film ne fait plus
// que charger la sauvegarde et appuyer sur les touches.
//
// Journal : le chemin donné par la variable d'environnement HADRON_SOUND (sans elle, l'outil
// ne fait rien) ; chaque ligne commence par « préfixe;scène;image » comme dans les films Lua,
// la scène venant de HADRON_SOUND_SCENE (« attente » par défaut).
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

using BizHawk.Client.Common;
using BizHawk.Client.EmuHawk;
using BizHawk.Emulation.Common;

namespace Hadron.Sound
{
    [ExternalTool("Hadron : son")]
    public sealed class SoundTool : ToolFormBase, IExternalToolForm
    {
        private const string Bus9 = "ARM9 System Bus";

        [RequiredService] public IDebuggable Debuggable { get; set; }
        [RequiredService] public IEmulator Emulator { get; set; }
        [RequiredService] public IMemoryDomains Domains { get; set; }

        protected override string WindowTitleStatic => "Hadron : son";

        private readonly List<MemoryCallbackDelegate> _callbacks = new List<MemoryCallbackDelegate>();
        private StreamWriter _log;
        private string _scene = "attente";
        private MemoryDomain _bus9, _bus7, _wram7;
        private IDictionary<string, RegisterValue> _regs;
        private static readonly string[] Hex = BuildHex();

        // État des guets (comme les variables locales des scripts Lua).
        private uint _robo1, _robo2;          // RoboBody des deux Robos (MatchStart), 0 avant
        private uint _stageTable;             // la table de l'arène, apprise au premier appel
        private int _turn;                    // rang du tour du fil du son de l'ARM7
        private readonly Dictionary<string, string> _last = new Dictionary<string, string>();
        private readonly byte[] _driver = new byte[DriverSize];
        private const uint DriverBase = 0x03808C04;
        private const int DriverSize = 16 * 0x54 + 16 * 0x24 + 32 * 0x40;

        private static string[] BuildHex()
        {
            var t = new string[256];
            for (int b = 0; b < 256; b++) t[b] = b.ToString("X2");
            return t;
        }

        public override void Restart()
        {
            Stop();
            string path = Environment.GetEnvironmentVariable("HADRON_SOUND");
            if (string.IsNullOrEmpty(path)) return;
            _scene = Environment.GetEnvironmentVariable("HADRON_SOUND_SCENE") ?? "attente";
            _log = new StreamWriter(path, false, new UTF8Encoding(false), 1 << 20);
            _bus9 = Domains[Bus9];
            _bus7 = Domains["ARM7 System Bus"];
            _wram7 = Domains["ARM7 WRAM"];
            _robo1 = _robo2 = _stageTable = 0;
            _turn = 0;
            _spu = 0;
            _last.Clear();
            Array.Clear(_marked, 0, _marked.Length);
            _hooks.Clear();
            Hook(0x020E747C, MatchStart);
            AddSoundHooks();
            AddDriverHooks();
            AddNitroHooks();
            // Un seul guet sur toutes les adresses (comme l'outil de couverture) : BizHawk
            // compare chaque instruction à chaque guet posé, ce qui coûte bien plus qu'un bit
            // regardé ici.
            MemoryCallbackDelegate cb = OnExecute;
            _callbacks.Add(cb);
            Debuggable.MemoryCallbacks.Add(new MemoryCallback(Bus9, MemoryCallbackType.Execute, "HadronSound", cb, null, null));
        }

        // Les adresses guettées : un bit par demi-mot, de 0x02000000 (RAM principale) à
        // 0x03818000 (fin du pilote son de l'ARM7) ; les guets d'une adresse, dans l'ordre posé.
        private const uint MarkLow = 0x02000000, MarkHigh = 0x03818000;
        private readonly uint[] _marked = new uint[(MarkHigh - MarkLow) / 2 / 32];
        private readonly Dictionary<uint, List<Action>> _hooks = new Dictionary<uint, List<Action>>();

        private void Hook(uint address, Action action)
        {
            if (!_hooks.TryGetValue(address, out var list)) _hooks[address] = list = new List<Action>();
            list.Add(action);
            uint i = (address - MarkLow) >> 1;
            _marked[i >> 5] |= 1u << (int)(i & 31);
        }

        // À chaque instruction (des deux processeurs) : le moins possible avant le bit.
        private uint? OnExecute(uint address, uint value, uint flags)
        {
            uint i = (address - MarkLow) >> 1; // hors de la zone, la soustraction déborde : index énorme
            if (i < _marked.Length * 32u && (_marked[i >> 5] & (1u << (int)(i & 31))) != 0
                && _hooks.TryGetValue(address, out var list))
            {
                foreach (var action in list)
                {
                    _regs = null;
                    action();
                }
            }
            return null;
        }

        // Les registres, lus une fois par déclenchement.
        private uint R9(int n) => Reg("ARM9 r" + n);
        private uint R7(int n) => Reg("ARM7 r" + n);
        private uint Reg(string name)
        {
            if (_regs == null) _regs = Debuggable.GetCpuFlagsAndRegisters();
            return (uint)_regs[name].Value;
        }

        private static string X(uint v) => v.ToString("X");
        private static string S(uint v) => ((int)v).ToString();
        private string Cycles() => Debuggable.TotalExecutedCycles.ToString();
        private uint U32(MemoryDomain d, uint a) => d.PeekUint(a, false);
        private string Call9() => X((R9(14) & 0xFFFFFFFE) - 4);

        private void Write(params string[] fields)
        {
            var line = new StringBuilder(64);
            line.Append(fields[0]).Append(';').Append(_scene).Append(';').Append(Emulator.Frame);
            for (int i = 1; i < fields.Length; i++) line.Append(';').Append(fields[i]);
            _log.WriteLine(line.ToString());
        }

        private string Bytes(MemoryDomain d, long address, int size, byte[] into = null, int at = 0)
        {
            var text = new StringBuilder(size * 2);
            for (int i = 0; i < size; i++)
            {
                byte b = into != null ? into[at + i] : d.PeekByte(address + i);
                text.Append(Hex[b]);
            }
            return text.ToString();
        }

        private void Changed(string prefix, string kind, int n, string text)
        {
            string key = prefix + kind + n;
            if (!_last.TryGetValue(key, out var old) || old != text)
            {
                _last[key] = text;
                // Le pilote écrit aussi le rang du tour (driver_hooks.lua) ; NitroSystem non.
                if (prefix == "aD") Write(prefix, _turn.ToString(), kind, n.ToString(), text);
                else Write(prefix, kind, n.ToString(), text);
            }
        }

        // ---- launch_film.lua : les deux Robos du combat ---------------------------------------

        private void MatchStart()
        {
            uint basis = R9(0);
            _robo1 = basis;
            _robo2 = basis + U32(_bus9, 0x020E78B0);
        }

        private uint RoboTable(int n)
        {
            uint body = n == 1 ? _robo1 : _robo2;
            return body == 0 ? 0 : U32(_bus9, body + 0x304 + 0x734);
        }

        // ---- sound_hooks.lua (nombres hexadécimaux sur 8 chiffres, comme ce script) ---------------

        private static string X8(uint v) => v.ToString("X8");
        private string Call8() => X8((R9(14) & 0xFFFFFFFE) - 4);

        private string Robo(uint t)
        {
            for (int n = 1; n <= 2; n++)
                if (RoboTable(n) != 0 && RoboTable(n) == t) return n.ToString();
            return X8(t);
        }

        private string HandleName(uint h)
        {
            var tables = new (string, uint, uint)[]
            {
                ("1", RoboTable(1), 31), ("2", RoboTable(2), 31), ("a", _stageTable, 8), ("c", U32(_bus9, 0x020C7F6C), 71),
            };
            foreach (var (name, basis, count) in tables)
            {
                if (basis != 0 && h >= basis && h - basis < count * 0x18 && (h - basis) % 0x18 == 0)
                    return name + ":" + (h - basis) / 0x18;
            }
            return X8(h);
        }

        private string CString(uint address)
        {
            var s = new StringBuilder();
            for (uint i = 0; i < 32; i++)
            {
                byte c = _bus9.PeekByte(address + i);
                if (c == 0) break;
                s.Append((char)c);
            }
            return s.ToString();
        }

        private void AddSoundHooks()
        {
            Hook(0x02035894, () => Write("sR", Robo(R9(0)), S(R9(1)), Call8()));
            Hook(0x02035650, () => { _stageTable = R9(0); Write("sA", X8(R9(0)), S(R9(1)), Call8()); });
            Hook(0x0203585C, () => Write("sX", "RoboSeStop", Robo(R9(0)), S(R9(1)), S(R9(2)), Call8()));
            Hook(0x02035824, () => Write("sX", "RoboSeStopArc", Robo(R9(0)), S(R9(1)), S(R9(2)), Call8()));
            Hook(0x02035618, () => { _stageTable = R9(0); Write("sX", "StageSeStop", X8(R9(0)), S(R9(1)), S(R9(2)), Call8()); });
            Hook(0x02036E74, () =>
            {
                uint h = R9(0);
                Write("sP", HandleName(h), S(R9(1)), U32(_bus9, h + 4).ToString(), U32(_bus9, 0x027FFC3C).ToString(), Call8());
            });
            Hook(0x020AEAE0, () =>
            {
                uint sp = R9(13);
                Write("sS", HandleName(R9(0)), S(R9(1)), S(R9(2)), S(R9(3)), S(U32(_bus9, sp)), S(U32(_bus9, sp + 4)));
            });
            Hook(0x020AEC14, () => Write("sQ", S(R9(1)), S(R9(2)), S(R9(3)), S(U32(_bus9, R9(13))), Call8()));
            Hook(0x02037104, () => Write("sM", CString(R9(0)), Call8()));
            Hook(0x02037154, () => Write("sB", S(R9(0)), Call8()));
            Hook(0x02037408, () => Write("sN", S(R9(0)), Call8()));
            Hook(0x0203609C, () => Write("sC", S(R9(1)), Call8()));
            Hook(0x02035FEC, () => Write("sY", S(R9(0)), S(R9(1)), Call8()));
            Hook(0x02035EA0, () => Write("sU", S(R9(0)), S(R9(1)), S(R9(2)), Call8()));
            // Intermède « le son des écrans » (2026-11-30) : la pile des musiques, le jeu de sons,
            // le fondu de la musique et les arrêts d'ensemble. Pile : jeu de sons et musique en
            // cours au moment de l'appel (SoundSetCurrent, SoundBgmCurrent), et la hauteur.
            string setBgm() => S(U32(_bus9, 0x020C7F5C)) + ";" + S(U32(_bus9, 0x020BAA9C)) + ";" + S(U32(_bus9, 0x020C7F64));
            Hook(0x02037594, () => Write("sK", "push", setBgm(), Call8()));
            Hook(0x0203750C, () => Write("sK", "pop", setBgm(), Call8()));
            Hook(0x02037690, () => Write("sL", S(R9(0)), S(U32(_bus9, 0x020C7F5C)), Call8()));
            Hook(0x02037454, () => Write("sF", S(R9(0)), S(R9(1)), Call8()));
            Hook(0x02037648, () => Write("sZ", "StopAll", "-", "-", Call8()));
            Hook(0x0203602C, () => Write("sZ", "PlayersStopFade", S(R9(0)), "-", Call8()));
            Hook(0x02036E08, () => Write("sZ", "SeqStopFade", HandleName(R9(0)), S(R9(1)), Call8()));
            Hook(0x02035DD0, () => Write("sZ", "StopByArcName", X8(R9(0)), CString(R9(1)), Call8()));
        }

        // ---- driver_hooks.lua -------------------------------------------------------------------

        private uint Stack7(int k) => U32(_bus7, R7(13) + (uint)(4 * k));

        private void Stamped(params string[] fields)
        {
            // Palier 4b : puis le BlipTimer de melonDS (512 par mélange depuis le début de
            // l'image) : entre quels mélanges tombe l'écriture, sans deviner leur phase.
            var all = new string[fields.Length + 2];
            fields.CopyTo(all, 0);
            all[fields.Length] = Cycles();
            all[fields.Length + 1] = BlipTimer();
            Write(all);
        }

        private string BlipTimer()
        {
            if (_spu == 0) _spu = FindSpu();
            var b = new byte[4];
            return _spu > 1 && Peek(_spu + 48, b, 4) ? X((uint)I32(b, 0)) : "-";
        }

        private void AddDriverHooks()
        {
            string t() => _turn.ToString();
            Hook(0x03800604, () =>
            {
                _turn++;
                Write("aU", t(), Cycles());
                SpuSnapshot("U");
                for (int i = 0; i < DriverSize; i++) _driver[i] = _wram7.PeekByte(DriverBase - 0x03800000 + i);
                for (int n = 0; n < 16; n++) Changed("aD", "C", n, Bytes(null, 0, 0x54, _driver, n * 0x54));
                for (int n = 0; n < 16; n++) Changed("aD", "P", n, Bytes(null, 0, 0x24, _driver, 16 * 0x54 + n * 0x24));
                for (int n = 0; n < 32; n++) Changed("aD", "K", n, Bytes(null, 0, 0x40, _driver, 16 * 0x54 + 16 * 0x24 + n * 0x40));
                uint shared = U32(_wram7, 0x03808C00 - 0x03800000);
                if (shared != 0) Changed("aD", "W", 0, Bytes(_bus7, shared, 0x2A0));
                Changed("aD", "R", 0, Bytes(_wram7, 0x038082F8 - 0x03800000, 4));
            });
            Hook(0x038007E0, () =>
            {
                var cnt = new string[19];
                cnt[0] = "aE";
                cnt[1] = t();
                for (int n = 0; n < 16; n++) cnt[2 + n] = X(U32(_bus7, 0x04000400u + 0x10u * (uint)n));
                cnt[18] = Cycles();
                Write(cnt);
                SpuSnapshot("E");
            });
            Hook(0x03802E6C, () => Write("aP", t(), Cycles()));
            Hook(0x038024A8, () => Write("aK", t(), Cycles(), X(R7(5) & 0xFFFF)));
            Hook(0x03802418, () => Write("aM", t(), R7(0).ToString()));
            Hook(0x038013A4, () => Write("aN", t(), X((R7(1) - 0x03809144) / 0x24), X((R7(0) - 0x03809384) / 0x40),
                X(R7(2)), X(R7(3)), X(Stack7(0))));
            Hook(0x037FF398, () => Stamped("aW", t(), "S", X(R7(0)), X(R7(1)), X(R7(2)), X(R7(3)),
                X(Stack7(0)), X(Stack7(1)), X(Stack7(2)), X(Stack7(3)), X(Stack7(4)), X(Stack7(5))));
            Hook(0x037FF168, () => Stamped("aW", t(), "T", X(R7(0)), X(R7(1) & 0xFFFF)));
            Hook(0x037FF180, () => Stamped("aW", t(), "V", X(R7(0)), X(R7(1)), X(R7(2))));
            Hook(0x037FF0EC, () => Stamped("aW", t(), "A", X(R7(0)), X(R7(1))));
            Hook(0x037FF204, () => Stamped("aW", t(), "X", X(R7(0)), X(R7(1))));
            // Palier 4b : l'instruction même qui écrit le registre (le guet d'entrée ci-dessus
            // vient quelques instructions plus tôt, un mélange peut tomber entre les deux) :
            //   aR;t;sorte;canal;BlipTimer   (sorte B : un bit de départ, avec r2, l'octet écrit ;
            //   l'instruction est conditionnelle et passe pour tout canal dont un drapeau est
            //   levé : r0 n'y vaut l'adresse du registre que si le canal part, 0 sinon)
            void store(uint address, string kind, int reg) => Hook(address, () =>
            {
                uint at = R7(reg);
                if (kind == "B" && at == 0) return;
                var f = new List<string> { "aR", t(), kind, ((at >> 4) & 0xF).ToString() };
                if (kind == "B") f.Add(X(R7(2)));
                f.Add(BlipTimer());
                Write(f.ToArray());
            });
            store(0x037FF424, "S", 1);
            store(0x037FF178, "T", 0);
            store(0x037FF1E8, "V", 0);
            store(0x037FF110, "A", 2);
            store(0x037FF224, "X", 12);
            store(0x038007C4, "B", 0);
            Hook(0x038022C4, () => Write("aS", t(), X(R7(0)), X(R7(1)), X(R7(2)), X(R7(3))));
            Hook(0x038022A4, () => Write("aG", t(), X(R7(0))));
            Hook(0x0380222C, () => Write("aX", t(), X(R7(0))));
        }

        // ---- nns_hooks.lua ----------------------------------------------------------------------

        private void AddNitroHooks()
        {
            Hook(0x020ABEB8, () =>
            {
                Write("nM", Cycles());
                for (int n = 0; n < 16; n++) Changed("nD", "P", n, Bytes(_bus9, 0x020E123C + 0x44 * n, 0x44));
                Changed("nD", "L", 0, Bytes(_bus9, 0x020E1224, 12));
                Changed("nD", "L", 1, Bytes(_bus9, 0x020E1230, 12));
                foreach (int n in new[] { 0, 10, 11 }) Changed("nD", "G", n, Bytes(_bus9, 0x020E167C + 0x24 * n, 0x24));
                var bgm = new List<string>();
                foreach (uint at in new uint[] { 0x020BAA9C, 0x020BAA7C, 0x020BAA94, 0x020C7F44 }) bgm.Add(X(U32(_bus9, at)));
                Changed("nD", "B", 0, string.Join(",", bgm));
            });
            Hook(0x02098824, () => Write("nF", Cycles(), Call9()));
            foreach (var (kind, address, count) in new[] { ("S", 0x0209841Cu, 4), ("G", 0x020983F0u, 1), ("X", 0x02098450u, 1), ("V", 0x020983D8u, 2), ("P", 0x020983C0u, 2) })
            {
                Hook(address, () =>
                {
                    var f = new List<string> { "nC", Cycles(), kind };
                    for (int k = 0; k < count; k++) f.Add(X(R9(k)));
                    Write(f.ToArray());
                });
            }
            Hook(0x020ACAAC, () => Write("nV", Cycles(), X(R9(0)), X(R9(1)), Call9()));
            foreach (var (kind, address, regs, words) in new[] { ("S", 0x020AEAE0u, 4, 2), ("Q", 0x020AEC14u, 4, 1), ("X", 0x020AC9D0u, 2, 0), ("Y", 0x020AC900u, 3, 0), ("Z", 0x020AC96Cu, 2, 0), ("A", 0x020AC8C0u, 1, 0), ("K", 0x020ABE64u, 0, 0), ("R", 0x020AC89Cu, 1, 0) })
            {
                Hook(address, () =>
                {
                    var f = new List<string> { "nA", Cycles(), kind, Call9() };
                    for (int k = 0; k < regs; k++) f.Add(X(R9(k)));
                    for (int k = 0; k < words; k++) f.Add(X(U32(_bus9, R9(13) + (uint)(4 * k))));
                    Write(f.ToArray());
                });
            }
        }

        // ---- la puce son de melonDS (palier 4b) ---------------------------------------------------
        //
        // Image : les registres de la puce sont en écriture seule pour le jeu, et l'état de ses
        // canaux (position dans l'échantillon, minuteur, ADPCM) n'existe que dans melonDS. On le
        // photographie directement dans la mémoire de BizHawk (le bloc waterbox du cœur), comme
        // spu_read.py, mais de l'intérieur du processus : l'objet `melonDS::SPU` est cherché une
        // fois (ses 16 canaux numérotés), puis relu à chaque photo.
        //
        //   aZ;t;U|E;BlipTimer;last;cnt,master,bias;c0;…;c15   au début (aU) et à la fin (aE)
        //     de la mise à jour des registres ; chaque canal : Cnt,SrcAddr,TimerReload,LoopPos,
        //     Length,KeyOn,Timer,Pos,CurSample,ADPCMVal,ADPCMIndex,ADPCMValLoop,ADPCMIndexLoop,
        //     ADPCMCurByte (hexadécimal ; LoopPos et Length en octets, comme melonDS)
        //   aB;L|R;factor;offset;avail;integrator;buf0,…,buf31   après chaque image (blip_buf,
        //     la sortie lue et remise à zéro par EndFrame : ce qui reste pour l'image suivante)

        [System.Runtime.InteropServices.DllImport("kernel32.dll")]
        private static extern IntPtr GetCurrentProcess();

        [System.Runtime.InteropServices.DllImport("kernel32.dll")]
        private static extern bool ReadProcessMemory(IntPtr process, IntPtr address, byte[] buffer, IntPtr size, out IntPtr read);

        [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
        private struct MemoryInfo
        {
            public ulong BaseAddress, AllocationBase;
            public uint AllocationProtect, Padding0;
            public ulong RegionSize;
            public uint State, Protect, Type, Padding1;
        }

        [System.Runtime.InteropServices.DllImport("kernel32.dll")]
        private static extern IntPtr VirtualQuery(IntPtr address, out MemoryInfo info, IntPtr length);

        private const ulong BlockStart = 0x36F00000000, BlockEnd = 0x36F21551000; // spu_read.py
        private const int ChannelsAt = 104, ChannelSize = 128, SpuSize = ChannelsAt + 16 * ChannelSize;
        private ulong _spu;            // l'objet SPU, 0 : pas encore cherché, 1 : introuvable
        private readonly byte[] _spuRaw = new byte[SpuSize];

        // Lu sans risque : une page absente fait échouer la lecture au lieu de fermer BizHawk.
        private bool Peek(ulong address, byte[] into, int size)
        {
            return ReadProcessMemory(GetCurrentProcess(), (IntPtr)(long)address, into, (IntPtr)size, out IntPtr read)
                && (long)read == size;
        }

        private static int I32(byte[] b, int at) => BitConverter.ToInt32(b, at);

        private bool IsSpu(ulong at)
        {
            if (!Peek(at, _spuRaw, SpuSize)) return false;
            long nds = BitConverter.ToInt64(_spuRaw, 24);
            for (int n = 0; n < 16; n++)
            {
                int c = ChannelsAt + n * ChannelSize;
                if (I32(_spuRaw, c + 4) != n || BitConverter.ToInt64(_spuRaw, c + 120) != nds) return false;
            }
            double rate = BitConverter.ToDouble(_spuRaw, 8);
            int mix = I32(_spuRaw, 76);
            return rate >= 8000 && rate <= 200000 && (mix == 704 || mix == 1024);
        }

        private ulong FindSpu()
        {
            var found = new List<ulong>();
            var chunk = new byte[0x1000000 + 132];
            ulong address = BlockStart;
            while (address < BlockEnd)
            {
                if (VirtualQuery((IntPtr)(long)address, out var info, (IntPtr)System.Runtime.InteropServices.Marshal.SizeOf<MemoryInfo>()) == IntPtr.Zero) break;
                ulong end = Math.Min(info.BaseAddress + info.RegionSize, BlockEnd);
                bool readable = info.State == 0x1000 && info.Protect != 0 && info.Protect != 1 && (info.Protect & 0x100) == 0;
                for (ulong at = address; readable && at < end; at += 0x1000000)
                {
                    int size = (int)Math.Min(0x1000000, end - at);
                    if (!Peek(at, chunk, size)) continue;
                    // Num = 14 en + 4 d'un canal, Num = 15 en + 4 du suivant (motif de spu_read.py).
                    for (int i = 0; i + 4 + ChannelSize <= size; i += 4)
                    {
                        if (I32(chunk, i) != 14 || I32(chunk, i + ChannelSize) != 15) continue;
                        ulong basis = at + (ulong)i - 4 - 14 * ChannelSize - ChannelsAt;
                        if (IsSpu(basis)) found.Add(basis);
                    }
                }
                address = end;
            }
            Write("a#", "SPU", found.Count == 1 ? found[0].ToString("X") : "introuvable:" + found.Count);
            return found.Count == 1 ? found[0] : 1;
        }

        private void SpuSnapshot(string when)
        {
            if (_spu == 0) _spu = FindSpu();
            if (_spu == 1 || !Peek(_spu, _spuRaw, SpuSize)) return;
            var f = new List<string>
            {
                "aZ", _turn.ToString(), when, X((uint)I32(_spuRaw, 48)),
                BitConverter.ToInt16(_spuRaw, 72) + "," + BitConverter.ToInt16(_spuRaw, 74),
                X(BitConverter.ToUInt16(_spuRaw, 88)) + "," + _spuRaw[90] + "," + X(BitConverter.ToUInt16(_spuRaw, 92)),
            };
            for (int n = 0; n < 16; n++)
            {
                int c = ChannelsAt + n * ChannelSize;
                var v = new[]
                {
                    (uint)I32(_spuRaw, c + 8), (uint)I32(_spuRaw, c + 12), BitConverter.ToUInt16(_spuRaw, c + 16),
                    (uint)I32(_spuRaw, c + 20), (uint)I32(_spuRaw, c + 24), _spuRaw[c + 31], (uint)I32(_spuRaw, c + 32),
                    (uint)I32(_spuRaw, c + 36), (uint)BitConverter.ToInt16(_spuRaw, c + 46), (uint)I32(_spuRaw, c + 52),
                    (uint)I32(_spuRaw, c + 56), (uint)I32(_spuRaw, c + 60), (uint)I32(_spuRaw, c + 64), _spuRaw[c + 68],
                };
                f.Add(string.Join(",", Array.ConvertAll(v, X)));
            }
            Write(f.ToArray());
        }

        private readonly byte[] _blip = new byte[32 + 32 * 4];

        private void BlipSnapshot()
        {
            if (_log == null || _spu <= 1) return;
            var pointer = new byte[16];
            if (!Peek(_spu + 32, pointer, 16)) return;
            for (int side = 0; side < 2; side++)
            {
                if (!Peek((ulong)BitConverter.ToInt64(pointer, 8 * side), _blip, _blip.Length)) return;
                var buf = new string[32];
                for (int k = 0; k < 32; k++) buf[k] = I32(_blip, 32 + 4 * k).ToString();
                Write("aB", side == 0 ? "L" : "R", BitConverter.ToUInt64(_blip, 0).ToString("X"),
                    BitConverter.ToUInt64(_blip, 8).ToString("X"), I32(_blip, 16).ToString(),
                    I32(_blip, 24).ToString(), string.Join(",", buf));
            }
        }

        // ---- fin ---------------------------------------------------------------------------------

        protected override void UpdateAfter()
        {
            BlipSnapshot();
            _log?.Flush();
        }

        protected override void FastUpdateAfter() => UpdateAfter();

        private void Stop()
        {
            foreach (var cb in _callbacks) Debuggable.MemoryCallbacks.Remove(cb);
            _callbacks.Clear();
            _log?.Flush();
            _log?.Dispose();
            _log = null;
        }

        protected override void OnFormClosed(System.Windows.Forms.FormClosedEventArgs e)
        {
            Stop();
            base.OnFormClosed(e);
        }
    }
}
