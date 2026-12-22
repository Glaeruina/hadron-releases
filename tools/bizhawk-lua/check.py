"""Vérifie la syntaxe de nos scripts Lua avec le Lua de BizHawk, sans lancer l'émulateur.

Image : on demande au Lua de BizHawk de « lire et traduire » chaque script sans le jouer.
Une phrase mal formée (chaîne non fermée, `end` manquant…) donne la même erreur que la
fenêtre de BizHawk, ligne comprise, mais avant tout lancement.

Détail : on charge `lua54.dll` (la bibliothèque Lua 5.4 livrée avec BizHawk) par `ctypes`,
puis `luaL_loadbufferx` compile le texte sans l'exécuter. Les fonctions propres à BizHawk
(`memory`, `event`…) ne sont pas appelées : seule la syntaxe est vérifiée.

Usage : python tools/bizhawk-lua/check.py [script.lua...]   (code de sortie 1 si une erreur)
Sans argument : tous les scripts .lua du dossier (avant, rien n'était vérifié, en silence).
"""

import ctypes
import pathlib
import sys

LUA_DLL = r"C:\Emulators\BizHawk\dll\lua54.dll"


def main(paths: list[str]) -> int:
    lua = ctypes.CDLL(LUA_DLL)
    lua.luaL_newstate.restype = ctypes.c_void_p
    lua.luaL_loadbufferx.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t,
                                     ctypes.c_char_p, ctypes.c_char_p]
    lua.lua_tolstring.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
    lua.lua_tolstring.restype = ctypes.c_char_p
    lua.lua_close.argtypes = [ctypes.c_void_p]

    failures = 0
    for path in paths:
        with open(path, "rb") as f:
            source = f.read()
        state = lua.luaL_newstate()
        # Mode b"t" : texte seulement ; le nom « @chemin » fait citer le fichier dans l'erreur.
        status = lua.luaL_loadbufferx(state, source, len(source), b"@" + path.encode(), b"t")
        if status == 0:
            print(f"ok      {path}")
        else:
            failures += 1
            message = lua.lua_tolstring(state, -1, None).decode("utf-8", "replace")
            print(f"ERREUR  {message}")
        lua.lua_close(state)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:] or sorted(str(p) for p in pathlib.Path(__file__).parent.glob("*.lua"))))
