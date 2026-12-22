// Trouve le code que l'analyse de Ghidra n'atteint pas en suivant les appels (outil Hadron).
//
// Image : Ghidra explore le programme en suivant les panneaux (« va en 037f8468 »). Mais
// certaines pièces n'ont pas de panneau, seulement leur adresse notée sur un papier : les
// fonctions appelées par pointeur (interruptions, tables de rappels). Ce script lit les
// papiers (les mots de données qui valent une adresse de code) et y ouvre une fonction.
//
// Deux passes, répétées tant qu'elles trouvent quelque chose :
//  1. pointeurs : chaque mot de données aligné dont la valeur tombe dans un bloc exécutable,
//     sur des octets encore inconnus ; adresse impaire = Thumb (convention ARM de `bx`) ;
//  2. débuts de fonction ARM : un mot inconnu aligné de la forme `stmdb sp!, {…, lr}`
//     (0xE92D4xxx), le début habituel d'une fonction qui en appelle d'autres.
// Après chaque tour, l'analyse de Ghidra reprend sur ce qui a changé.
//
// Usage : en -postScript d'analyzeHeadless, avant DumpListing.java.
//@category Hadron

import java.math.BigInteger;
import java.util.ArrayList;
import java.util.List;

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.lang.Register;
import ghidra.program.model.listing.CodeUnit;
import ghidra.program.model.listing.Data;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;

public class FindPointedCode extends GhidraScript {
    @Override
    protected void run() throws Exception {
        for (int round = 1; round <= 10; round++) {
            int pointed = 0;
            int prologues = 0;
            for (Long target : pointerTargets()) {
                if (start(target)) {
                    pointed++;
                }
            }
            for (Long target : prologueTargets()) {
                if (start(target)) {
                    prologues++;
                }
            }
            int computed = 0;
            for (Long target : computedJumpTargets()) {
                if (resume(target)) {
                    computed++;
                }
            }
            println(String.format(
                "tour %d : %d fonctions par pointeur, %d par début ARM, %d suites de saut calculé",
                round, pointed, prologues, computed));
            if (pointed + prologues + computed == 0) {
                break;
            }
            analyzeChanges(currentProgram);
        }
    }

    /** Ouvre une fonction en `target` (bit 0 = Thumb). Faux si rien de neuf n'est né. */
    private boolean start(long target) throws Exception {
        boolean thumb = (target & 1) != 0;
        Address at = toAddr(target & ~1L);
        if (!isUnknown(at)) {
            return false;
        }
        Register tmode = currentProgram.getRegister("TMode");
        currentProgram.getProgramContext().setValue(tmode, at, at,
            thumb ? BigInteger.ONE : BigInteger.ZERO);
        DisassembleCommand cmd = new DisassembleCommand(at, null, true);
        cmd.applyTo(currentProgram, monitor);
        if (getInstructionAt(at) == null) {
            return false; // des octets qui ne se lisent pas comme du code : on laisse
        }
        if (getFunctionAt(at) == null) {
            createFunction(at, null);
        }
        return true;
    }

    /**
     * 3. saut calculé `add pc, pc, rX…` (ARM) : le processeur lit pc = adresse + 8, et saute
     * donc dans les instructions qui suivent, alignées en table (boucle déroulée d'une
     * division, par exemple). Ghidra s'arrête au saut ; on reprend la lecture juste après.
     */
    private List<Long> computedJumpTargets() {
        List<Long> found = new ArrayList<>();
        for (ghidra.program.model.listing.Instruction insn
                : currentProgram.getListing().getInstructions(true)) {
            String text = insn.toString().replace(" ", "");
            if (text.startsWith("add") && text.contains("pc,pc,")) {
                long next = insn.getAddress().getOffset() + insn.getLength();
                if (isUnknown(toAddr(next))) {
                    found.add(next);
                }
            }
        }
        return found;
    }

    /** Reprend la lecture du code en `target`, sans y ouvrir de fonction (même mode). */
    private boolean resume(long target) {
        Address at = toAddr(target);
        if (!isUnknown(at)) {
            return false;
        }
        new DisassembleCommand(at, null, true).applyTo(currentProgram, monitor);
        return getInstructionAt(at) != null;
    }

    private boolean isUnknown(Address at) {
        // Piège : getDataAt() des scripts ne rend que les données définies (null pour des
        // octets inconnus). Le Listing, lui, rend aussi les octets inconnus (non définis).
        Data d = currentProgram.getListing().getDataAt(at);
        return d != null && !d.isDefined() && executable(at.getOffset());
    }

    private boolean executable(long a) {
        MemoryBlock b = currentProgram.getMemory().getBlock(toAddr(a & ~1L));
        return b != null && b.isInitialized() && b.isExecute();
    }

    /** Les mots de données qui valent une adresse dans un bloc exécutable. */
    private List<Long> pointerTargets() throws Exception {
        List<Long> found = new ArrayList<>();
        Listing listing = currentProgram.getListing();
        Memory memory = currentProgram.getMemory();
        for (MemoryBlock block : memory.getBlocks()) {
            if (!block.isInitialized()) {
                continue;
            }
            for (CodeUnit unit : listing.getCodeUnits(block.getStart(), true)) {
                if (unit.getAddress().compareTo(block.getEnd()) > 0) {
                    break;
                }
                long a = unit.getAddress().getOffset();
                if (!(unit instanceof Data) || (a & 3) != 0
                    || a + 4 > block.getEnd().getOffset() + 1) {
                    continue;
                }
                long v = memory.getInt(unit.getAddress()) & 0xFFFFFFFFL;
                // Une adresse ARM paire doit être alignée sur 4 ; une Thumb est impaire.
                boolean plausible = (v & 1) != 0 || (v & 3) == 0;
                // Une adresse de table de données ressemble à une adresse de fonction. Garde-fou
                // pour l'ARM : la première instruction d'une fonction est sans condition
                // (4 bits du haut = 0xE, « toujours »). Les tables d'octets, elles, commencent
                // le plus souvent par de petites valeurs (exemple : 03807f40, une courbe).
                if (plausible && (v & 1) == 0 && executable(v)
                    && ((memory.getInt(toAddr(v)) >>> 28) & 0xF) != 0xE) {
                    plausible = false;
                }
                if (plausible && executable(v) && isUnknown(toAddr(v & ~1L))) {
                    found.add(v);
                }
            }
        }
        return found;
    }

    /** Les mots inconnus alignés qui ressemblent à `stmdb sp!, {…, lr}`. */
    private List<Long> prologueTargets() throws Exception {
        List<Long> found = new ArrayList<>();
        Memory memory = currentProgram.getMemory();
        for (MemoryBlock block : memory.getBlocks()) {
            if (!block.isInitialized() || !block.isExecute()) {
                continue;
            }
            AddressSet set = new AddressSet(block.getStart(), block.getEnd());
            for (Address at = set.getMinAddress(); at.compareTo(block.getEnd()) < 0;
                    at = at.add(4)) {
                if ((at.getOffset() & 3) != 0 || !isUnknown(at)) {
                    continue;
                }
                long w = memory.getInt(at) & 0xFFFFFFFFL;
                if ((w & 0xFFFF4000L) == 0xE92D4000L) {
                    found.add(at.getOffset());
                }
            }
        }
        return found;
    }
}
