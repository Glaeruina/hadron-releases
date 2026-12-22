-- Phase 5, EXP-017 (relevé 17) : l'airdash dans la chaîne. Même relevé que walk_trace.lua
-- (même départ, même SETUP, mêmes lignes), avec un parcours d'airdashes et un autre fichier :
-- traces/airdash_trace.log.
--
-- L'airdash part quand A est appuyé EN L'AIR et qu'il reste des airdashes (S + 3, 2 au départ
-- d'un saut d'après les relevés précédents) ; sa direction vient de la croix.
--
-- Lancement (par l'assistant) :
--   EmuHawk.exe --fullscreen --lua=...\airdash_trace.lua ...\rom\cra-usa.nds

local U, D, L, R = { Up = true }, { Down = true }, { Left = true }, { Right = true }
local function with_a(t)
  local out = { A = true }
  for k, v in pairs(t) do out[k] = v end
  return out
end

OUT_OVERRIDE = "C:/hadron/traces/airdash_trace.log"
SEQUENCE_OVERRIDE = {
  { {}, 10 },
  -- Saut, puis airdash vers le haut de la croix au sommet, puis atterrissage et reprise.
  { { A = true }, 12 }, { {}, 6 }, { with_a(U), 2 }, { U, 6 }, { {}, 70 },
  -- Saut, airdash SANS direction.
  { { A = true }, 12 }, { {}, 6 }, { { A = true }, 2 }, { {}, 70 },
  -- Saut, deux airdashes de suite (bas, puis droite), puis un troisième appui (plus d'airdash).
  { { A = true }, 12 }, { {}, 4 }, { with_a(D), 2 }, { D, 14 }, { with_a(R), 2 }, { R, 14 },
  { with_a(L), 2 }, { {}, 80 },
  -- Saut en marchant, airdash à gauche.
  { L, 6 }, { with_a(L), 2 }, { L, 6 }, { with_a(L), 2 }, { L, 10 }, { {}, 80 },
}

dofile("C:/hadron/tools/bizhawk-lua/walk_trace.lua")
