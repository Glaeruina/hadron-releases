// L'empreinte de chaque image (12.4, EXP-073, demande du développeur : des relevés plus rapides).
//
// Image : au lieu de photographier chaque image (une capture PNG par image : 58 000 fichiers,
// 1,9 Go, ≈ 20 s de compression pour 4 000 images), on note son « code-barres » : une empreinte
// de 64 bits de ses pixels. Le juge compare l'empreinte de notre dessin à celle du jeu ; une image
// différente se refait ensuite en vraie capture, depuis la sauvegarde d'état la plus proche.
//
// L'empreinte : FNV-1a 64 bits sur les octets R, G, B de chaque pixel, ligne par ligne, de l'image
// que BizHawk montre (IVideoProvider : 256 × 384 pour la DS, l'écran du haut puis celui du bas,
// sans espace ; la même image que les captures de client.screenshot). Base 0xCBF29CE484222325,
// multiplicateur 0x100000001B3.
//
// Journal : le chemin donné par la variable d'environnement HADRON_FRAMES_LOG (sans elle, l'outil
// ne fait rien). Une ligne par image jouée, à la fin de l'image :
//   F;image de l'émulateur;largeur;hauteur;empreinte (16 chiffres hexadécimaux)
// L'image de l'émulateur est le compteur après l'image (1 à l'allumage) : la capture de l'image n
// d'un film parti de l'allumage (screens.lua) a l'empreinte de la ligne F;n + 1 (vérifié par
// png_hash.py, 2026-12-04). Lignes terminées par \r\n.
using System;
using System.IO;
using System.Text;

using BizHawk.Client.Common;
using BizHawk.Client.EmuHawk;
using BizHawk.Emulation.Common;

namespace Hadron.Frames
{
    [ExternalTool("Hadron : empreintes")]
    public sealed class FramesTool : ToolFormBase, IExternalToolForm
    {
        [RequiredService] public IEmulator Emulator { get; set; }
        [RequiredService] public IVideoProvider Video { get; set; }

        protected override string WindowTitleStatic => "Hadron : empreintes";

        private StreamWriter _log;

        public override void Restart()
        {
            _log?.Dispose();
            _log = null;
            string path = Environment.GetEnvironmentVariable("HADRON_FRAMES_LOG");
            if (string.IsNullOrEmpty(path)) return;
            _log = new StreamWriter(path, false, new UTF8Encoding(false), 1 << 16);
            _log.WriteLine("#;HadronFrames;1;FNV-1a 64 sur R, G, B");
        }

        protected override void UpdateAfter()
        {
            if (_log == null) return;
            int[] pixels = Video.GetVideoBuffer();
            int width = Video.BufferWidth, height = Video.BufferHeight;
            ulong hash = 0xCBF29CE484222325UL;
            const ulong prime = 0x100000001B3UL;
            int count = Math.Min(pixels.Length, width * height);
            for (int i = 0; i < count; i++)
            {
                int argb = pixels[i];
                hash = (hash ^ (byte)(argb >> 16)) * prime;
                hash = (hash ^ (byte)(argb >> 8)) * prime;
                hash = (hash ^ (byte)argb) * prime;
            }
            _log.Write("F;");
            _log.Write(Emulator.Frame);
            _log.Write(';');
            _log.Write(width);
            _log.Write(';');
            _log.Write(height);
            _log.Write(';');
            _log.WriteLine(hash.ToString("X16"));
        }

        protected override void FastUpdateAfter() => UpdateAfter();

        protected override void OnFormClosed(System.Windows.Forms.FormClosedEventArgs e)
        {
            _log?.Dispose();
            _log = null;
            base.OnFormClosed(e);
        }
    }
}
