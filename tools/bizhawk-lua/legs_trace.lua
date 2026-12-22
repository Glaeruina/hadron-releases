-- Phase 8, sous-étape 2 (EXP-027, relevé 1) : toutes les jambes équipées tour à tour
-- (equip_leg.lua) dans l'arène de test, notre Robo (SP_07) au repos. Sans personne devant.
-- ROM USA. Lancé par l'assistant.
--
-- Une passe par fiche (LEGS ; leg001 d'abord, témoin) : sauvegarde, equip_leg, R, 150 images
-- sans toucher, puis lecture du bloc de réglages. Pendant la passe :
--   - LoadPerformFile (0x02096A20) : le nom demandé pour les jambes (catégorie 11), le nôtre
--     d'abord (l'adversaire, fichier try001, demande leg999 ensuite) ;
--   - LoadFile (0x0203F4FC) : les modèles de jambes chargés (leg_parts/…).
-- À la fin : les mots de S + 0x39F0 à 0x3AC0 (même relevé que bodies_trace.lua).
--
-- Sortie : traces/legs_trace.log
--   L;fiche équipée;nom demandé (catégorie 11)
--   M;fiche équipée;chemin du modèle chargé
--   F;fiche équipée;décalage;mot   (hexadécimal, mot de 4 octets à S + décalage)

local STATE = "C:/Emulators/BizHawk/NDS/State/combat-depart.State"
local OUT = "C:/hadron/traces/legs_trace.log"
local BUS = "ARM9 System Bus"
local S = 0x021C0248
local LEGS = LEGS_OVERRIDE or {
  "leg001", "leg002", "leg003", "leg004", "leg005", "leg006", "leg007", "leg008", "leg009",
  "leg00a", "leg00b", "leg010", "leg011", "leg012", "leg013", "leg014", "leg015", "leg016",
  "leg017", "leg018", "leg019", "leg020", "leg021", "leg022", "leg023", "leg025", "leg026",
  "leg027", "leg998", "leg999",
}

EQUIP_ONLY = true
dofile("C:/hadron/tools/bizhawk-lua/equip_leg.lua")
EQUIP_ONLY = nil

local log = assert(io.open(OUT, "w"))
local function reg(n) return emu.getregister("ARM9 r" .. n) end
local function read_text(addr)
  local chars = {}
  for i = 0, 95 do
    local c = memory.read_u8(addr + i, BUS)
    if c == 0 then break end
    chars[#chars + 1] = string.char(c)
  end
  return table.concat(chars)
end

local current = nil
event.on_bus_exec(function()
  if current and reg(0) == 11 then log:write("L;", current, ";", read_text(reg(1)), "\n") end
end, 0x02096A20, "LoadPerform")
event.on_bus_exec(function()
  if not current then return end
  local path = read_text(reg(0))
  if path:find("leg_parts/") then log:write("M;", current, ";", path, "\n") end
end, 0x0203F4FC, "Load")

for _, leg in ipairs(LEGS) do
  current = nil
  assert(savestate.load(STATE, true), "sauvegarde d'état introuvable : " .. STATE)
  equip_leg(leg)
  current = leg
  joypad.set({ R = true })
  emu.frameadvance()
  joypad.set({ R = true })
  emu.frameadvance()
  for _ = 1, 150 do emu.frameadvance() end
  for offset = 0x39F0, 0x3AC0 - 4, 4 do
    log:write("F;", leg, ";", string.format("%X", offset), ";",
      string.format("%08X", memory.read_u32_le(S + offset, BUS)), "\n")
  end
  log:flush()
end
current = nil
log:close()
client.exit()
