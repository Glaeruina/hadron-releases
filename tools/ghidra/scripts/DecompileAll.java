// Écrit le pseudo-C de toutes les fonctions du programme ouvert, une fois pour toutes : un
// fichier par fonction, <sortie>/<module>/<adresse>.c (module : main, itcm, ov000…ov004).
//
// Arguments : le dossier de sortie, hors du dépôt (extracted/decomp : du code du jeu, ignoré
// par git ; on le lit, on ne le recopie jamais) ; facultatif, un nom de module imposé à toutes
// les fonctions (arm7, dont les adresses ne disent pas le module ; « - » pour aucun) ; facultatif,
// une liste « module:adresse,… » : seules ces fonctions, avec 10 minutes chacune au lieu de 2
// (une grosse fonction dépasse parfois le délai quand tout est décompilé en parallèle).
// Usage, après ImportNames.java :
//   analyzeHeadless ghidra-project hadron-usa -process cra-usa.nds -readOnly -noanalysis
//     -scriptPath tools/ghidra/scripts -postScript DecompileAll.java extracted/decomp
//   … -postScript DecompileAll.java extracted/decomp - ov003:021486bc
//@category Hadron

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.decompiler.parallel.DecompileConfigurer;
import ghidra.app.decompiler.parallel.DecompilerCallback;
import ghidra.app.decompiler.parallel.ParallelDecompiler;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.util.task.TaskMonitor;

public class DecompileAll extends GhidraScript {
    @Override
    protected void run() throws Exception {
        Path out = Paths.get(getScriptArgs()[0]);
        String[] args = getScriptArgs();
        String forced = args.length > 1 && !args[1].equals("-") ? args[1] : null;
        List<String> only = args.length > 2 ? List.of(args[2].toLowerCase().split(",")) : null;
        List<Function> functions = new ArrayList<>();
        currentProgram.getFunctionManager().getFunctions(true).forEach(f -> {
            Address entry = f.getEntryPoint();
            String key = (forced != null ? forced : module(entry)) + ":"
                    + String.format("%08x", entry.getOffset());
            if (only == null || only.contains(key)) {
                functions.add(f);
            }
        });
        AtomicInteger failed = new AtomicInteger();
        long start = System.nanoTime();

        // Chaque fil a son propre décompilateur (un programme à part, lancé par Ghidra),
        // réglé comme dans l'interface : mêmes options que le projet.
        DecompileConfigurer configurer = decompiler -> {
            DecompileOptions options = new DecompileOptions();
            options.grabFromProgram(currentProgram);
            decompiler.setOptions(options);
            decompiler.toggleCCode(true);
        };
        DecompilerCallback<Void> callback = new DecompilerCallback<>(currentProgram, configurer) {
            @Override
            public Void process(DecompileResults result, TaskMonitor m) throws Exception {
                Function function = result.getFunction();
                Address entry = function.getEntryPoint();
                String module = forced != null ? forced : module(entry);
                String header = String.format("// %s %08x %s : pseudo-C de Ghidra, pour lire%n",
                        module, entry.getOffset(), function.getName());
                String body;
                if (result.decompileCompleted()) {
                    body = result.getDecompiledFunction().getC();
                } else {
                    failed.incrementAndGet();
                    body = "// échec : " + result.getErrorMessage() + "\n";
                }
                Path file = out.resolve(module).resolve(String.format("%08x.c", entry.getOffset()));
                Files.createDirectories(file.getParent());
                Files.writeString(file, header + body, StandardCharsets.UTF_8);
                return null;
            }
        };
        callback.setTimeout(only == null ? 120 : 600); // secondes par fonction
        try {
            ParallelDecompiler.decompileFunctions(callback, functions, monitor);
        } finally {
            callback.dispose();
        }
        println(String.format("%d fonctions, %d échecs, %.1f s", functions.size(), failed.get(),
                (System.nanoTime() - start) / 1e9));
    }

    // Le module d'une adresse : l'overlay d'après son espace (arm9_ov002 → ov002), sinon
    // l'ITCM ou la DTCM d'après leur plage, sinon le programme principal.
    private static String module(Address address) {
        String space = address.getAddressSpace().getName();
        if (space.startsWith("arm9_ov")) {
            return space.substring("arm9_".length(), "arm9_".length() + 5);
        }
        long offset = address.getOffset();
        if (offset >= 0x01ff8000L && offset < 0x02000000L) {
            return "itcm";
        }
        if (offset >= 0x027e0000L && offset < 0x027e4000L) {
            return "dtcm";
        }
        return "main";
    }
}
