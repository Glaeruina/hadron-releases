// Recopie notre table des noms (tools/disasm/names.csv) dans le programme ouvert : chaque
// fonction nommée prend notre nom, et notre rôle en commentaire de tête ; chaque autre adresse
// (donnée, point au milieu d'une fonction) reçoit une étiquette et le rôle en commentaire.
//
// Arguments : le chemin de names.csv ; facultatif, le seul module à prendre (arm7, pour le
// programme ARM7 importé à part ; sans lui, toutes les lignes sauf l'ARM7). Usage (projet du
// dépôt, enregistré à la fin) :
//   analyzeHeadless ghidra-project hadron-usa -process cra-usa.nds -noanalysis
//     -scriptPath tools/ghidra/scripts -postScript ImportNames.java tools/disasm/names.csv
//
// Relançable : un nom changé dans la table remplace l'ancien.
// shortcut: une ligne retirée de la table laisse son ancien nom dans le projet ; si cela
// arrive, reconstruire le projet (tools/ghidra/README.md).
//@category Hadron

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.Arrays;

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSpace;
import ghidra.program.model.listing.CodeUnit;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class ImportNames extends GhidraScript {
    @Override
    protected void run() throws Exception {
        String only = getScriptArgs().length > 1 ? getScriptArgs()[1] : null;
        int functions = 0, labels = 0, skipped = 0, missing = 0, failed = 0;
        for (String line : Files.readAllLines(Paths.get(getScriptArgs()[0]), StandardCharsets.UTF_8)) {
            if (line.isBlank() || line.startsWith("#")) {
                continue;
            }
            // module;adresse;nom;rôle;source — le rôle peut contenir des « ; », la source est
            // toujours le dernier champ.
            String[] parts = line.split(";", -1);
            String module = parts[0], name = parts[2];
            String role = String.join(";", Arrays.copyOfRange(parts, 3, parts.length - 1));
            String source = parts[parts.length - 1];
            // Le programme ARM9 du projet n'a pas l'ARM7 (tools/disasm/README.md), et le
            // programme ARM7 n'a que lui.
            if (only != null ? !module.equals(only) : module.equals("arm7")) {
                skipped++;
                continue;
            }
            Address address = resolve(module, Long.parseLong(parts[1], 16));
            if (address == null) {
                println("hors mémoire : " + line);
                missing++;
                continue;
            }
            String comment = "[" + name + "] " + role + " (source : " + source + ")";
            try {
                Function function = getFunctionAt(address);
                if (function != null) {
                    // Une fonction : notre nom remplace celui de dsd (func_ov002_…).
                    function.setName(name, SourceType.USER_DEFINED);
                    setPlateComment(address, comment);
                    functions++;
                } else {
                    // Une donnée ou un point dans une fonction : étiquette principale.
                    createLabel(address, name, true, SourceType.USER_DEFINED);
                    currentProgram.getListing().setComment(address, CodeUnit.PRE_COMMENT, comment);
                    labels++;
                }
            } catch (Exception e) {
                println("refusé (" + e.getMessage() + ") : " + line);
                failed++;
            }
        }
        println(String.format("fonctions %d, étiquettes %d, autre programme %d, hors mémoire %d, refusées %d",
                functions, labels, skipped, missing, failed));
    }

    // Le module de la table → l'espace d'adresses de Ghidra. Le programme principal, l'ITCM et
    // la DTCM sont dans l'espace par défaut ; chaque overlay a le sien (arm9_ov002::…), plus un
    // pour sa mémoire non initialisée (arm9_ov002.bss::…).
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
