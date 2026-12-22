// La carte de couverture (intermède « ménage et optimisation », palier 6, pas 4) : quelles
// adresses du code de l'ARM9 s'exécutent pendant une scène.
//
// Image : un surligneur posé sur le code du jeu. Chaque instruction exécutée coche une case
// d'un grand tableau (un bit par adresse paire, de l'ITCM à la fin de la RAM principale) ; la
// première fois qu'une case est cochée, l'adresse est notée dans le journal.
//
// Pourquoi en C# : un crochet Lua appelé à chaque instruction ramène BizHawk à moins d'une
// image par seconde, et un crochet par fonction coûte autant de comparaisons par instruction
// qu'il y a de crochets (mesuré par tools/bizhawk-lua/hook_cost.lua). Ici, un seul crochet,
// et presque rien à faire par instruction.
//
// Les overlays partagent leurs adresses : à chaque chargement ou retrait d'un overlay
// (FS_LoadOverlay, FS_UnloadOverlay, signatures dsd), toute la zone des overlays est décochée,
// et l'outil note, à la fin de l'image, quelques octets de chaque place d'overlay : le script
// de dépouillement (coverage.py) y reconnaît l'overlay présent.
//
// Journal : le chemin donné par la variable d'environnement HADRON_COVERAGE, plus « .log »
// (sans elle, l'outil ne fait rien). Lignes : « S;image » (une sauvegarde d'état a été chargée
// en cours de route : tout est décoché), « F;image;octets place A;octets place B »,
// « O;image;load|unload;r0;r1 », « H;image;adresse ».
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

using BizHawk.Client.Common;
using BizHawk.Client.EmuHawk;
using BizHawk.Emulation.Common;

namespace Hadron.Coverage
{
    [ExternalTool("Hadron : couverture")]
    public sealed class CoverageTool : ToolFormBase, IExternalToolForm
    {
        // La zone surveillée : de l'ITCM (0x01FF8000) à la fin de la RAM principale (4 Mo).
        private const uint Low = 0x01FF8000;
        private const uint High = 0x02400000;
        // La zone des overlays de CRA (ov000 à ov004, les deux places : docs/re/memory-map.md).
        private const uint OverlayLow = 0x020E2740;
        private const uint OverlayHigh = 0x0218AB60;
        private const uint SlotB = 0x02118020;
        // Signatures de dsd (tools/ghidra/symbols-usa.md).
        private const uint LoadOverlay = 0x02075548;
        private const uint UnloadOverlay = 0x020754F4;

        // Les services de l'émulateur : BizHawk les remplit avant Restart (attribut RequiredService).
        [RequiredService] public IDebuggable Debuggable { get; set; }
        [RequiredService] public IEmulator Emulator { get; set; }
        [RequiredService] public IMemoryDomains Domains { get; set; }

        private readonly uint[] _seen = new uint[(High - Low) / 2 / 32];
        private readonly List<uint> _fresh = new List<uint>();
        private readonly List<string> _events = new List<string>();
        private MemoryCallbackDelegate _callback;
        private StreamWriter _log;
        private bool _fingerprint = true;
        private long _lastFrame = -1;

        // BizHawk refuse qu'un outil change lui-même son titre (Text) : il le lit ici.
        protected override string WindowTitleStatic => "Hadron : couverture";

        // Appelée par BizHawk quand les services sont prêts (au chargement de l'outil, à chaque
        // nouveau jeu) : on (re)pose le crochet.
        public override void Restart()
        {
            Stop();
            string path = Environment.GetEnvironmentVariable("HADRON_COVERAGE");
            if (string.IsNullOrEmpty(path))
            {
                return; // HADRON_COVERAGE absente : rien n'est relevé
            }
            _log = new StreamWriter(path + ".log", false, new UTF8Encoding(false));
            _log.WriteLine("#;HadronCoverage;1;de 0x01FF8000 à 0x02400000");
            Array.Clear(_seen, 0, _seen.Length);
            _fingerprint = true;
            _callback = OnExecute;
            // address: null = toutes les adresses ; un seul crochet.
            Debuggable.MemoryCallbacks.Add(new MemoryCallback(
                "ARM9 System Bus", MemoryCallbackType.Execute, "HadronCoverage", _callback, null, null));
        }

        // À chaque instruction de l'ARM9. Le moins possible : un bit, et la première fois une note.
        private uint? OnExecute(uint address, uint value, uint flags)
        {
            uint index = (address - Low) >> 1; // hors de la zone, la soustraction déborde : index énorme
            if (index < _seen.Length * 32u)
            {
                uint bit = 1u << (int)(index & 31);
                ref uint word = ref _seen[index >> 5];
                if ((word & bit) == 0)
                {
                    word |= bit;
                    _fresh.Add(address);
                }
            }
            if (address == LoadOverlay || address == UnloadOverlay)
            {
                OverlayEvent(address == LoadOverlay ? "load" : "unload");
            }
            return null; // ne rien changer
        }

        // Un overlay va changer : on note ses arguments (r0 = processeur, r1 = numéro, SDK
        // NitroSystem) et on décoche toute la zone des overlays.
        private void OverlayEvent(string kind)
        {
            var regs = Debuggable.GetCpuFlagsAndRegisters();
            _events.Add($"O;{Emulator.Frame};{kind};{regs["ARM9 r0"].Value};{regs["ARM9 r1"].Value}");
            uint first = (OverlayLow - Low) >> 1, last = (OverlayHigh - Low) >> 1;
            for (uint i = first; i < last; i++)
            {
                _seen[i >> 5] &= ~(1u << (int)(i & 31));
            }
            _fingerprint = true;
        }

        // À la fin de chaque image : on recopie ce qui est nouveau dans le journal.
        protected override void UpdateAfter() => Flush();

        protected override void FastUpdateAfter() => Flush();

        private void Flush()
        {
            if (_log == null)
            {
                return;
            }
            long frame = Emulator.Frame;
            // Le numéro a sauté : une sauvegarde d'état a été chargée en cours de route. On le
            // dit (S) et on repart de zéro ; cette image-là est incomplète (ses adresses déjà
            // vues avant le chargement n'ont pas été notées). La sauvegarde de départ se charge
            // donc au lancement (--load-state), avant toute image.
            // (Même numéro qu'au dernier passage : la fermeture, pas un chargement.)
            if (_lastFrame >= 0 && frame != _lastFrame + 1 && frame != _lastFrame)
            {
                _log.WriteLine($"S;{frame}");
                Array.Clear(_seen, 0, _seen.Length);
                _fingerprint = true;
            }
            foreach (string e in _events)
            {
                _log.WriteLine(e);
            }
            _events.Clear();
            if (_fingerprint)
            {
                _log.WriteLine($"F;{frame};{Peek(OverlayLow)};{Peek(SlotB)}");
                _fingerprint = false;
            }
            foreach (uint address in _fresh)
            {
                _log.WriteLine($"H;{frame};{address:x8}");
            }
            _fresh.Clear();
            _log.Flush();
            _lastFrame = frame;
        }

        // 32 octets d'une place d'overlay, à partir de son 16ᵉ (après d'éventuels en-têtes).
        private string Peek(uint address)
        {
            var bus = Domains["ARM9 System Bus"];
            var text = new StringBuilder(64);
            for (uint i = 0; i < 32; i++)
            {
                text.Append(bus.PeekByte(address + 16 + i).ToString("x2"));
            }
            return text.ToString();
        }

        private void Stop()
        {
            if (_callback != null)
            {
                Debuggable.MemoryCallbacks.Remove(_callback);
                _callback = null;
            }
            // À la fermeture, le cœur peut être déjà arrêté : relire la mémoire (Peek) plante BizHawk.
            _fingerprint = false;
            Flush();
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
