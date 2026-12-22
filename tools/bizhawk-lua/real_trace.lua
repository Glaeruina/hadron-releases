-- Phase 5, EXP-017 (relevé 18) : marche, saut et airdash dans un VRAI combat (décision du
-- 2026-11-15 : vérifier, avant de clore la Phase 5, le mode de caméra et les déplacements face
-- à un adversaire qui bouge et attaque). Même relevé que walk_trace.lua, autre départ :
-- vrai-combat-deploye.State (créé par launch_trace.lua, 60 images après la sortie du cube).
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\real_trace.lua ...\rom\cra-usa.nds

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local function with_a(t)
  local out = { A = true }
  for k, v in pairs(t) do out[k] = v end
  return out
end

STATE_OVERRIDE = "C:/Emulators/BizHawk/NDS/State/vrai-combat-deploye.State"
SKIP_LAUNCH = true
SETUP_OVERRIDE = { { {}, 10 } }
OUT_OVERRIDE = "C:/hadron/traces/real_trace.log"
SEQUENCE_OVERRIDE = {
  -- Marche.
  { U, 16 }, { D, 16 }, { R, 16 }, { L, 16 }, { {}, 20 },
  { R, 10 }, { U, 10 }, { L, 10 }, { D, 10 }, { {}, 20 },
  -- Saut sur place, saut en marchant.
  { { A = true }, 12 }, { {}, 50 },
  { D, 6 }, { with_a(D), 2 }, { D, 30 }, { {}, 40 },
  -- Airdash avec direction, airdash sans direction.
  { { A = true }, 12 }, { {}, 4 }, { with_a(U), 2 }, { U, 10 }, { {}, 70 },
  { { A = true }, 12 }, { {}, 4 }, { { A = true }, 2 }, { {}, 70 },
  -- Encore de la marche.
  { L, 20 }, { R, 20 }, { U, 20 }, { D, 20 }, { {}, 40 },
}

dofile("C:/hadron/tools/bizhawk-lua/walk_trace.lua")
