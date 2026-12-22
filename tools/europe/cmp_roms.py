"""Compare l'arbre USA et l'arbre Europe (anglais = sans suffixe)."""
import hashlib, os, sys, collections

usa, eu = sys.argv[1], sys.argv[2]
LANGS = ("_de", "_es", "_fr", "_it", "_en")

def walk(root):
    out = {}
    for d, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(d, f)
            out[os.path.relpath(p, root).replace("\\", "/")] = p
    return out

def h(p):
    return hashlib.sha1(open(p, "rb").read()).hexdigest()

U, E = walk(usa), walk(eu)
base = {k: v for k, v in E.items() if not k.endswith(LANGS)}
loc = {k: v for k, v in E.items() if k.endswith(LANGS)}

same, diff, only_u, only_e = [], [], [], []
for k in sorted(U):
    if k not in base:
        only_u.append(k)
    elif h(U[k]) == h(base[k]):
        same.append(k)
    else:
        diff.append(k)
only_e = sorted(k for k in base if k not in U)

def by_dir(lst):
    c = collections.Counter(k.split("/")[1] if k.startswith("data/") else k.split("/")[0] for k in lst)
    return dict(sorted(c.items()))

print("USA", len(U), "EU", len(E), "EU base", len(base), "EU localisés", len(loc))
print("identiques", len(same), by_dir(same))
print("différents", len(diff), by_dir(diff))
print("seulement USA", len(only_u), only_u[:40])
print("seulement EU (base)", len(only_e), only_e[:40])
# fichiers localisés : la base existe-t-elle toujours, et toutes les langues ?
stems = collections.defaultdict(set)
for k in loc:
    stems[k[:-3]].add(k[-2:])
incomplete = {s: v for s, v in stems.items() if len(v) != 5 or s not in base}
print("fichiers localisés (racines)", len(stems), by_dir(stems))
print("racines incomplètes", incomplete)
print("différents (liste)", diff[:200])

pat = collections.defaultdict(list)
for s, v in stems.items():
    key = ("base+" if s in base else "") + ",".join(sorted(v))
    pat[key].append(s)
for k, v in sorted(pat.items(), key=lambda x: -len(x[1])):
    exts = collections.Counter(os.path.splitext(s)[1] for s in v)
    print(f"{k:22} {len(v):4} {dict(exts)} ex: {v[:3]}")
