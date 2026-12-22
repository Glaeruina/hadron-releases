-- EXP-010, partie B : relever des entrées et des sorties réelles des fonctions d'arithmétique
-- (FX_*, VEC_*), pour en faire les vecteurs de test de hadron-fx. ROM USA.
--
-- Principe : une accroche à l'ENTRÉE de chaque fonction note ses arguments ; une accroche sur
-- son « bx lr » (retour à l'appelant) note le résultat. Adresses lues dans EXP-010, partie A.
-- Toutes ces fonctions sont dans main (toujours chargé) : pas de test d'overlay à faire.
--
-- Une ligne par appel, nombres en DÉCIMAL SIGNÉ (faciles à relire en Rust) :
--   image;fonction;entrées...;=;sorties...
-- On garde les 200 premiers appels de chaque fonction, puis 1 sur 50, au plus 1500 par
-- fonction. Une division par 0 est toujours notée (cas inconnu, voir EXP-010).
--
-- À charger dans DeSmuME (Tools > Lua Scripting > Run), puis jouer ~20 s de combat.

local LOG_PATH = "C:/hadron/traces/fx_trace.log"
local FIRST, EVERY, MAX = 200, 50, 1500

local log = io.open(LOG_PATH, "w")
local calls, kept = {}, {}

-- Les registres et les mots de la mémoire arrivent non signés : on les remet en signé 32 bits.
local function s32(v)
  if v >= 0x80000000 then return v - 0x100000000 end
  return v
end
local function reg(name) return s32(memory.getregister(name)) end
local function word(addr) return s32(memory.readdword(addr)) end
local function vec(addr) return { word(addr), word(addr + 4), word(addr + 8) } end

-- Décide si on garde cet appel (et compte les appels).
local function wanted(name, force)
  calls[name] = (calls[name] or 0) + 1
  kept[name] = kept[name] or 0
  local n = calls[name]
  if force or (kept[name] < MAX and (n <= FIRST or n % EVERY == 0)) then
    kept[name] = kept[name] + 1
    return true
  end
  return false
end

local function write(name, inputs, outputs)
  local line = string.format("%d;%s;%s;=;%s", emu.framecount(), name,
    table.concat(inputs, ";"), table.concat(outputs, ";"))
  if log then log:write(line, "\n") end
end

-- Une fonction « entrée -> sortie » : `enter` rend les entrées, `leave(entrées)` les sorties.
local pending = {}
local function trace(name, entry, exits, enter, leave, force)
  memory.registerexec(entry, function() pending[name] = enter() end)
  for _, exit in ipairs(exits) do
    memory.registerexec(exit, function()
      local inputs = pending[name]
      if inputs == nil then return end
      local outputs = leave(inputs, exit)
      if outputs == nil then return end -- sortie conditionnelle non prise
      pending[name] = nil
      if wanted(name, force and force(inputs)) then
        local flat = {}
        for _, v in ipairs(inputs) do
          if type(v) == "table" then for _, c in ipairs(v) do flat[#flat + 1] = c end
          else flat[#flat + 1] = v end
        end
        write(name, flat, outputs)
      end
    end)
  end
end

-- Divisions entières 32/32.
trace("Div32", 0x02069E18, { 0x02069E5C },
  function() return { reg("r0"), reg("r1") } end,
  function() return { reg("r0") } end,
  function(i) return i[2] == 0 end)
trace("Mod32", 0x02069DC0, { 0x02069E04 },
  function() return { reg("r0"), reg("r1") } end,
  function() return { reg("r0") } end,
  function(i) return i[2] == 0 end)

-- Division 20.12 : lancée par FX_DivAsync (a, b) ou FX_InvAsync (b), lue par FX_GetDivResult.
local div = nil
memory.registerexec(0x02069E70, function() div = { "FX_Div", reg("r0"), reg("r1") } end)
memory.registerexec(0x02069ED4, function() div = { "FX_Inv", 4096, reg("r0") } end)
-- Contrôle : la sortie note aussi le dénominateur relu dans le diviseur (DIV_DENOM,
-- 0x04000298). S'il diffère de b, la division a été lancée par un autre chemin.
memory.registerexec(0x02069F40, function() -- bx lr de FX_GetDivResult
  if div == nil then return end
  local name, a, b = div[1], div[2], div[3]
  div = nil
  if wanted(name, b == 0) then write(name, { a, b }, { reg("r0"), word(0x04000298) }) end
end)
memory.registerexec(0x02069F68, function() -- bx lr de FX_GetDivResultFx64 (quotient 64 bits)
  if div == nil then return end
  local name, a, b = div[1] .. "64", div[2], div[3]
  div = nil
  if wanted(name, b == 0) then write(name, { a, b }, { reg("r0"), reg("r1") }) end
end)

-- Racine 20.12 (la sortie « x <= 0 -> 0 » n'est pas accrochée : seul le cas normal est relevé).
trace("FX_Sqrt", 0x02069F74, { 0x02069FB8 },
  function() return { reg("r0") } end,
  function() return { reg("r0") } end)

-- Vecteurs. Les entrées sont lues à l'ENTRÉE : la sortie peut écraser l'entrée (sur place).
trace("VEC_Mag", 0x0206A3B4, { 0x0206A40C },
  function() return { vec(memory.getregister("r0")) } end,
  function() return { reg("r0") } end)
trace("VEC_Distance", 0x0206A038, { 0x0206A0B0 },
  function() return { vec(memory.getregister("r0")), vec(memory.getregister("r1")) } end,
  function() return { reg("r0") } end)
trace("VEC_DotProduct", 0x0206A4B8, { 0x0206A4F8 },
  function() return { vec(memory.getregister("r0")), vec(memory.getregister("r1")) } end,
  function() return { reg("r0") } end)

local out = {}
trace("VEC_CrossProduct", 0x0206A41C, { 0x0206A4B4 },
  function() out.cross = memory.getregister("r2")
    return { vec(memory.getregister("r0")), vec(memory.getregister("r1")) } end,
  function() return vec(out.cross) end)
trace("VEC_MultAdd", 0x0206A0C0, { 0x0206A11C },
  function() out.madd = memory.getregister("r3")
    return { reg("r0"), vec(memory.getregister("r1")), vec(memory.getregister("r2")) } end,
  function() return vec(out.madd) end)
trace("VEC_Normalize", 0x0206A274, { 0x0206A394 },
  function() out.norm = memory.getregister("r1"); return { vec(memory.getregister("r0")) } end,
  function() return vec(out.norm) end)

-- VEC_NormalizeOrUp a deux sorties : l'anticipée (vecteur nul) et la normale.
trace("VEC_NormalizeOrUp", 0x02024900, { 0x02024938, 0x02024A38 },
  function() out.up = memory.getregister("r1"); return { vec(memory.getregister("r0")) } end,
  function(i, exit)
    local v = i[1]
    local zero = v[1] == 0 and v[2] == 0 and v[3] == 0
    -- 0x02024938 (retour conditionnel) n'est pris que pour le vecteur nul ; l'accroche peut
    -- s'y déclencher même quand la condition est fausse : on ne garde que le bon cas.
    if (exit == 0x02024938) ~= zero then return nil end
    return vec(out.up)
  end)

-- Rotations sur place : (vecteur, angle).
trace("VEC_RotateY", 0x02024BB4, { 0x02024C4C },
  function() out.roty = memory.getregister("r0")
    return { vec(memory.getregister("r0")), reg("r1") } end,
  function() return vec(out.roty) end)
trace("VEC_RotateX", 0x02024C54, { 0x02024CEC },
  function() out.rotx = memory.getregister("r0")
    return { vec(memory.getregister("r0")), reg("r1") } end,
  function() return vec(out.rotx) end)

print("fx_trace : accroches posées, journal dans " .. LOG_PATH)
local frame = 0
while true do
  emu.frameadvance()
  frame = frame + 1
  if frame % 300 == 0 then
    if log then log:flush() end
    local parts = {}
    for name, n in pairs(calls) do parts[#parts + 1] = name .. " " .. kept[name] .. "/" .. n end
    table.sort(parts)
    print("gardés / appels : " .. table.concat(parts, ", "))
  end
end
