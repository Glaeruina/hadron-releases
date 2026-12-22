// Recopie l'atlas des structures (tools/disasm/structs.csv) dans le programme ouvert, puis pose
// les types des paramètres connus (tools/disasm/params.csv) : le pseudo-C écrit alors
// param_1->hp au lieu de *(int *)(param_1 + 0x34).
//
// Arguments : structs.csv, params.csv ; facultatif, le seul module des paramètres à prendre (arm7,
// comme pour ImportNames.java ; sans lui, tous sauf l'ARM7). Usage (après ImportNames.java, avant
// DecompileAll.java) :
//   analyzeHeadless ghidra-project hadron-usa -process cra-usa.nds -noanalysis
//     -scriptPath tools/ghidra/scripts -postScript ImportStructs.java
//     tools/disasm/structs.csv tools/disasm/params.csv
//
// L'atlas est vérifié en entier avant tout changement (type inconnu, champs qui se chevauchent,
// fin qui coupe un champ, nom en double) : à la moindre erreur, rien n'est écrit. Relançable :
// une structure du même nom est remplacée. Les types vont dans la catégorie /Hadron.
//@category Hadron

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSpace;
import ghidra.program.model.data.ArrayDataType;
import ghidra.program.model.data.ByteDataType;
import ghidra.program.model.data.CategoryPath;
import ghidra.program.model.data.CharDataType;
import ghidra.program.model.data.DataType;
import ghidra.program.model.data.DataTypeConflictHandler;
import ghidra.program.model.data.DataTypeManager;
import ghidra.program.model.data.FloatDataType;
import ghidra.program.model.data.IntegerDataType;
import ghidra.program.model.data.PointerDataType;
import ghidra.program.model.data.ShortDataType;
import ghidra.program.model.data.SignedByteDataType;
import ghidra.program.model.data.StructureDataType;
import ghidra.program.model.data.TypedefDataType;
import ghidra.program.model.data.Undefined4DataType;
import ghidra.program.model.data.UnsignedIntegerDataType;
import ghidra.program.model.data.UnsignedShortDataType;
import ghidra.program.model.data.VoidDataType;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Parameter;
import ghidra.program.model.listing.ParameterImpl;
import ghidra.util.exception.InvalidInputException;
import ghidra.program.model.pcode.HighFunctionDBUtil;
import ghidra.program.model.symbol.SourceType;

public class ImportStructs extends GhidraScript {
    private static final CategoryPath HADRON = new CategoryPath("/Hadron");
    private static final Pattern ARRAY = Pattern.compile("(.+)\\[(\\d+)\\]");
    // Taille des types de base de l'atlas (word = 4 octets de type inconnu).
    private static final Map<String, Integer> BASE = Map.ofEntries(Map.entry("u8", 1),
            Map.entry("s8", 1), Map.entry("u16", 2), Map.entry("s16", 2), Map.entry("u32", 4),
            Map.entry("s32", 4), Map.entry("word", 4), Map.entry("fx32", 4), Map.entry("angle", 2),
            Map.entry("ptr", 4), Map.entry("f32", 4), Map.entry("char", 1));

    // Un champ de l'atlas.
    private record Field(int offset, String type, String name, String comment) {}

    private final Map<String, List<Field>> structs = new LinkedHashMap<>();
    private final Map<String, Integer> ends = new HashMap<>();
    private final Map<String, Integer> sizes = new HashMap<>();
    private final Map<String, DataType> typedefs = new HashMap<>();
    private final Set<String> built = new HashSet<>();
    private final List<String> errors = new ArrayList<>();
    private DataTypeManager dtm;

    @Override
    protected void run() throws Exception {
        dtm = currentProgram.getDataTypeManager();
        readAtlas(Paths.get(getScriptArgs()[0]));

        // 1. Tout vérifier (tailles calculées depuis l'atlas seul) avant de toucher au programme.
        for (String name : structs.keySet()) {
            size(name, new HashSet<>());
        }
        if (!errors.isEmpty()) {
            errors.forEach(this::printerr);
            throw new IllegalArgumentException(errors.size() + " erreur(s) dans l'atlas : rien n'est changé");
        }

        // 2. Des coquilles vides d'abord : un pointeur (Robo* dans Robo) trouve ainsi sa cible.
        for (String name : structs.keySet()) {
            if (dtm.getDataType(HADRON, name) == null) {
                dtm.addDataType(new StructureDataType(HADRON, name, 0, dtm), DataTypeConflictHandler.KEEP_HANDLER);
            }
        }
        // 3. Chaque structure, ses structures incluses d'abord (build s'appelle lui-même).
        int fields = 0;
        for (String name : structs.keySet()) {
            build(name);
            fields += structs.get(name).size();
        }
        int typed = applyParams(Paths.get(getScriptArgs()[1]));
        println(String.format("structures %d, champs %d, fonctions typées %d", structs.size(), fields, typed));
    }

    // structure;décalage;type;nom;rôle;source — le rôle peut contenir des « ; ».
    private void readAtlas(Path path) throws Exception {
        for (String line : Files.readAllLines(path, StandardCharsets.UTF_8)) {
            if (line.isBlank() || line.startsWith("#")) {
                continue;
            }
            String[] p = line.split(";", -1);
            if (p.length < 6) {
                errors.add("moins de 6 champs : " + line);
                continue;
            }
            int offset;
            try {
                offset = Integer.decode(p[1]);
            } catch (NumberFormatException e) {
                errors.add("décalage illisible : " + line);
                continue;
            }
            String role = String.join(";", Arrays.copyOfRange(p, 4, p.length - 1));
            String source = p[p.length - 1];
            structs.computeIfAbsent(p[0], k -> new ArrayList<>());
            if (p[2].equals("end")) {
                ends.put(p[0], offset); // la taille de la structure
            } else {
                String comment = role.isEmpty() ? source : role + " (" + source + ")";
                structs.get(p[0]).add(new Field(offset, p[2], p[3], comment));
            }
        }
    }

    // La taille d'un type, d'après l'atlas seul ; note chaque erreur au passage.
    private int size(String spec, Set<String> visiting) {
        Matcher array = ARRAY.matcher(spec);
        if (array.matches()) {
            return Integer.parseInt(array.group(2)) * size(array.group(1), visiting);
        }
        if (spec.endsWith("*")) {
            String target = spec.substring(0, spec.length() - 1);
            if (!BASE.containsKey(target) && !structs.containsKey(target)) {
                errors.add("type inconnu : " + spec);
            }
            return 4;
        }
        if (BASE.containsKey(spec)) {
            return BASE.get(spec);
        }
        if (!structs.containsKey(spec)) {
            errors.add("type inconnu : " + spec);
            return 0;
        }
        if (sizes.containsKey(spec)) {
            return sizes.get(spec);
        }
        if (!visiting.add(spec)) {
            errors.add("structure incluse dans elle-même : " + spec);
            return 0;
        }
        List<Field> list = structs.get(spec);
        list.sort(Comparator.comparingInt(Field::offset));
        Set<String> names = new HashSet<>();
        int end = 0;
        String longest = null; // le champ qui va le plus loin jusqu'ici
        for (Field f : list) {
            if (f.offset() < end) {
                errors.add(String.format("%s : %s (0x%X) chevauche %s", spec, f.name(), f.offset(), longest));
            }
            if (!names.add(f.name())) {
                errors.add(spec + " : nom en double " + f.name());
            }
            int fieldEnd = f.offset() + size(f.type(), visiting);
            if (fieldEnd > end) {
                end = fieldEnd;
                longest = f.name();
            }
        }
        Integer declared = ends.get(spec);
        if (declared != null) {
            if (declared < end) {
                errors.add(String.format("%s : la fin 0x%X coupe le dernier champ (0x%X)", spec, declared, end));
            }
            end = declared;
        }
        visiting.remove(spec);
        sizes.put(spec, end);
        return end;
    }

    // Une structure de l'atlas dans le programme (remplace celle du même nom).
    private DataType build(String name) {
        if (built.contains(name)) {
            return dtm.getDataType(HADRON, name);
        }
        StructureDataType struct = new StructureDataType(HADRON, name, sizes.get(name), dtm);
        for (Field f : structs.get(name)) {
            DataType type = dataType(f.type());
            struct.replaceAtOffset(f.offset(), type, type.getLength(), f.name(), f.comment());
        }
        DataType resolved = dtm.addDataType(struct, DataTypeConflictHandler.REPLACE_HANDLER);
        built.add(name);
        return resolved;
    }

    // Le type Ghidra d'un type de l'atlas.
    private DataType dataType(String spec) {
        Matcher array = ARRAY.matcher(spec);
        if (array.matches()) {
            DataType element = dataType(array.group(1));
            return new ArrayDataType(element, Integer.parseInt(array.group(2)), element.getLength(), dtm);
        }
        if (spec.endsWith("*")) {
            String target = spec.substring(0, spec.length() - 1);
            // Une structure pointée n'a pas besoin d'être finie : sa coquille suffit.
            DataType pointee = structs.containsKey(target) ? dtm.getDataType(HADRON, target) : dataType(target);
            return new PointerDataType(pointee, dtm);
        }
        switch (spec) {
            case "u8": return ByteDataType.dataType;
            case "s8": return SignedByteDataType.dataType;
            case "char": return CharDataType.dataType; // texte (noms de fiches)
            case "u16": return UnsignedShortDataType.dataType;
            case "s16": return ShortDataType.dataType;
            case "u32": return UnsignedIntegerDataType.dataType;
            case "s32": return IntegerDataType.dataType;
            case "word": return Undefined4DataType.dataType;
            case "f32": return FloatDataType.dataType;
            case "ptr": return new PointerDataType(VoidDataType.dataType, dtm);
            case "fx32": return typedef("fx32", IntegerDataType.dataType);
            case "angle": return typedef("angle", UnsignedShortDataType.dataType);
            default: return build(spec);
        }
    }

    // fx32 (virgule fixe 20.12) et angle (16 bits pour un tour) : des noms sur des entiers.
    private DataType typedef(String name, DataType base) {
        return typedefs.computeIfAbsent(name, n -> dtm.addDataType(
                new TypedefDataType(HADRON, n, base, dtm), DataTypeConflictHandler.REPLACE_HANDLER));
    }

    // module;adresse;paramètre (1 = r0);type;source. Rend le nombre de fonctions typées.
    private int applyParams(Path path) throws Exception {
        Map<Function, TreeMap<Integer, DataType>> wanted = new LinkedHashMap<>();
        for (String line : Files.readAllLines(path, StandardCharsets.UTF_8)) {
            if (line.isBlank() || line.startsWith("#")) {
                continue;
            }
            String[] p = line.split(";", -1);
            String only = getScriptArgs().length > 2 ? getScriptArgs()[2] : null;
            if (only != null ? !p[0].equals(only) : p[0].equals("arm7")) {
                continue;
            }
            Address address = resolve(p[0], Long.parseLong(p[1], 16));
            Function function = address == null ? null : getFunctionAt(address);
            if (function == null) {
                printerr("pas de fonction à cette adresse : " + line);
                continue;
            }
            wanted.computeIfAbsent(function, k -> new TreeMap<>()).put(Integer.parseInt(p[2]), dataType(p[3]));
        }

        DecompInterface decompiler = new DecompInterface();
        DecompileOptions options = new DecompileOptions();
        options.grabFromProgram(currentProgram);
        decompiler.setOptions(options);
        decompiler.openProgram(currentProgram);
        try {
            for (Map.Entry<Function, TreeMap<Integer, DataType>> entry : wanted.entrySet()) {
                Function function = entry.getKey();
                // Le projet n'a jamais été analysé : les paramètres ne sont connus que du
                // décompilateur. On fige d'abord les siens (nombre, place, types devinés)...
                DecompileResults result = decompiler.decompileFunction(function, 60, monitor);
                if (result.decompileCompleted()) {
                    try {
                        HighFunctionDBUtil.commitParamsToDatabase(result.getHighFunction(), true,
                                HighFunctionDBUtil.ReturnCommitOption.COMMIT, SourceType.USER_DEFINED);
                    } catch (InvalidInputException e) {
                        // Un retour que Ghidra ne sait pas figer (stockage constant) : les
                        // paramètres seuls, sans le retour.
                        HighFunctionDBUtil.commitParamsToDatabase(result.getHighFunction(), true,
                                HighFunctionDBUtil.ReturnCommitOption.NO_COMMIT, SourceType.USER_DEFINED);
                        printerr("retour non figé : " + function.getName() + " (" + e.getMessage() + ")");
                    }
                }
                // ... puis on remplace les nôtres, en ajoutant ceux qu'il n'a pas vus.
                Parameter[] existing = function.getParameters();
                int count = Math.max(existing.length, entry.getValue().lastKey());
                List<ParameterImpl> params = new ArrayList<>();
                for (int i = 0; i < count; i++) {
                    DataType ours = entry.getValue().get(i + 1);
                    String name = i < existing.length ? existing[i].getName() : "param_" + (i + 1);
                    DataType type = ours != null ? ours
                            : i < existing.length ? existing[i].getDataType() : Undefined4DataType.dataType;
                    params.add(new ParameterImpl(name, type, currentProgram));
                }
                function.replaceParameters(params, Function.FunctionUpdateType.DYNAMIC_STORAGE_ALL_PARAMS,
                        true, SourceType.USER_DEFINED);
            }
        } finally {
            decompiler.dispose();
        }
        return wanted.size();
    }

    // Comme dans ImportNames.java (deux scripts Ghidra ne partagent pas simplement du code) :
    // main, itcm, dtcm → espace par défaut ; ov002 → arm9_ov002, puis arm9_ov002.bss.
    private Address resolve(String module, long offset) {
        String[] spaces = module.startsWith("ov")
                ? new String[] { "arm9_" + module, "arm9_" + module + ".bss" }
                : new String[] { null };
        for (String spaceName : spaces) {
            AddressSpace space = spaceName == null
                    ? currentProgram.getAddressFactory().getDefaultAddressSpace()
                    : currentProgram.getAddressFactory().getAddressSpace(spaceName);
            if (space == null) {
                continue;
            }
            Address address = space.getAddress(offset);
            if (currentProgram.getMemory().contains(address)) {
                return address;
            }
        }
        return null;
    }
}
