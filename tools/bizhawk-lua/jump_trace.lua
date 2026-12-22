-- Phase 5, EXP-017 (relevé 16) : la marche ET le saut branchés ensemble. Même relevé que
-- walk_trace.lua (même départ, même SETUP, mêmes lignes), avec un autre parcours et un autre
-- fichier : traces/jump_trace.log.
--
-- Piège : appuyer sur A EN L'AIR lance un airdash. Ici, A n'est appuyé qu'au sol (et tenu
-- pour sauter plus haut), jamais réappuyé avant l'atterrissage et la fin de la reprise.
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\jump_trace.lua ...\rom\cra-usa.nds

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local function with_a(t)
  local out = { A = true }
  for k, v in pairs(t) do out[k] = v end
  return out
end

OUT_OVERRIDE = "C:/hadron/traces/jump_trace.log"
SEQUENCE_OVERRIDE = {
  { {}, 10 },
  -- Petit saut sur place (A 2 images), puis grand saut (A tenu 20 images).
  { { A = true }, 2 }, { {}, 60 },
  { { A = true }, 20 }, { {}, 60 },
  -- Saut en marchant, direction gardée en l'air.
  { D, 6 }, { with_a(D), 2 }, { D, 30 }, { {}, 40 },
  -- Saut en marchant, direction changée en l'air.
  { U, 6 }, { with_a(U), 2 }, { U, 4 }, { R, 26 }, { {}, 40 },
  -- Grand saut avec direction (A tenu), retour.
  { L, 6 }, { with_a(L), 16 }, { L, 20 }, { {}, 40 },
  { R, 10 }, { D, 10 }, { {}, 40 },
}

dofile("C:/hadron/tools/bizhawk-lua/walk_trace.lua")
