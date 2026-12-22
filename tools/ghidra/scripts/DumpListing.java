// Écrit tout le désassemblage d'un programme analysé, un fichier texte par bloc de mémoire
// (outil Hadron). Sert pour l'ARM7, que dsd ne désassemble pas.
//
// Image : Ghidra a lu tout le livre ; ce script le photocopie page par page, avec le numéro
// de page (l'adresse) en marge de chaque ligne, pour qu'un grep tombe juste.
//
// Format d'une ligne : « ADRESSE  OCTETS  INSTRUCTION ». En tête de chaque fonction trouvée
// par Ghidra : « ; ==== func_ADRESSE (ARM|Thumb) ; appelée par : … ». Les octets que
// l'analyse n'a pas reconnus comme du code sont écrits en « .word » (ou .hword / .byte).
//
// Argument : le dossier de sortie (créé s'il manque). À la fin, la part de code par bloc.
// Les fichiers produits contiennent du code du jeu : ils vont dans extracted/, ignoré par git.
//@category Hadron

import java.io.File;
import java.io.PrintWriter;
import java.math.BigInteger;
import java.util.ArrayList;
import java.util.List;

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.lang.Register;
import ghidra.program.model.listing.CodeUnit;
import ghidra.program.model.listing.Data;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.symbol.Reference;

public class DumpListing extends GhidraScript {
    @Override
    protected void run() throws Exception {
        File out = new File(getScriptArgs()[0]);
        out.mkdirs();
        Listing listing = currentProgram.getListing();
        Register tmode = currentProgram.getRegister("TMode");

        for (MemoryBlock block : currentProgram.getMemory().getBlocks()) {
            if (!block.isInitialized()) {
                continue; // un bss n'a rien à lire
            }
            long codeBytes = 0;
            try (PrintWriter w = new PrintWriter(new File(out, block.getName() + ".s"), "UTF-8")) {
                w.printf("; bloc %s : %s..%s (%d octets)%n", block.getName(), block.getStart(),
                    block.getEnd(), block.getSize());
                // Octets non reconnus, gardés en attente pour les écrire par mots de 4.
                List<Byte> pending = new ArrayList<>();
                long pendingAt = 0;
                for (CodeUnit unit : listing.getCodeUnits(block.getStart(), true)) {
                    Address at = unit.getAddress();
                    if (at.compareTo(block.getEnd()) > 0) {
                        break;
                    }
                    long a = at.getOffset();
                    boolean undefined = unit instanceof Data && !((Data) unit).isDefined();
                    if (undefined) {
                        if (pending.isEmpty()) {
                            pendingAt = a;
                        }
                        pending.add(unit.getBytes()[0]);
                        // On vide le paquet à chaque frontière de mot.
                        if (((a + 1) & 3) == 0) {
                            flush(w, pendingAt, pending);
                        }
                        continue;
                    }
                    flush(w, pendingAt, pending);

                    Function f = getFunctionAt(at);
                    if (f != null) {
                        boolean thumb = tmode != null && BigInteger.ONE.equals(
                            currentProgram.getProgramContext().getValue(tmode, at, false));
                        w.printf("%n; ==== func_%08x (%s)%s%n", a, thumb ? "Thumb" : "ARM",
                            callers(at));
                    }
                    String text;
                    if (unit instanceof Instruction) {
                        text = unit.toString() + literal((Instruction) unit);
                        codeBytes += unit.getLength();
                    } else {
                        text = data((Data) unit);
                    }
                    w.printf("%08x  %-10s  %s%n", a, hex(unit.getBytes()), text);
                }
                flush(w, pendingAt, pending);
            }
            println(String.format("%-16s %6d octets, %5.1f %% de code", block.getName(),
                block.getSize(), 100.0 * codeBytes / block.getSize()));
        }
    }

    /**
     * Pour un `ldr rX, [constante]` : la valeur lue, en commentaire. Ghidra n'écrit que
     * l'adresse de la constante (le « pool » après la fonction) ; la valeur évite d'aller la
     * chercher quelques lignes plus bas.
     */
    private String literal(Instruction insn) throws Exception {
        String m = insn.getMnemonicString().toLowerCase();
        if (!m.startsWith("ldr") || !insn.toString().contains("[0x")) {
            return "";
        }
        for (Reference r : insn.getReferencesFrom()) {
            if (!r.getReferenceType().isRead() || !r.isMemoryReference()) {
                continue;
            }
            Address to = r.getToAddress();
            MemoryBlock b = currentProgram.getMemory().getBlock(to);
            if (b == null || !b.isInitialized()) {
                return "";
            }
            if (m.startsWith("ldrh") || m.startsWith("ldrsh")) {
                return String.format("  ; = 0x%04x", getShort(to) & 0xFFFF);
            }
            if (m.startsWith("ldrb") || m.startsWith("ldrsb")) {
                return String.format("  ; = 0x%02x", getByte(to) & 0xFF);
            }
            return String.format("  ; = 0x%08x", getInt(to));
        }
        return "";
    }

    /** Une donnée définie par Ghidra (constante, pointeur, chaîne…), dans notre écriture. */
    private String data(Data d) throws Exception {
        switch (d.getLength()) {
            case 4:
                return String.format(".word 0x%08x", getInt(d.getAddress()));
            case 2:
                return String.format(".hword 0x%04x", getShort(d.getAddress()) & 0xFFFF);
            case 1:
                return String.format(".byte 0x%02x", getByte(d.getAddress()) & 0xFF);
            default:
                return d.getDataType().getName() + " " + d.getDefaultValueRepresentation();
        }
    }

    /** Les adresses des appels vers une fonction, pour retrouver qui l'appelle. */
    private String callers(Address at) {
        StringBuilder sb = new StringBuilder();
        int n = 0;
        for (Reference r : getReferencesTo(at)) {
            if (r.getReferenceType().isCall()) {
                sb.append(n == 0 ? " ; appelée par :" : ",");
                sb.append(String.format(" %08x", r.getFromAddress().getOffset()));
                n++;
            }
        }
        return sb.toString();
    }

    /** Écrit les octets en attente : un .word si c'est un mot aligné entier, sinon octet par octet. */
    private void flush(PrintWriter w, long at, List<Byte> pending) {
        if (pending.isEmpty()) {
            return;
        }
        if (pending.size() == 4 && (at & 3) == 0) {
            long v = 0;
            for (int i = 3; i >= 0; i--) {
                v = (v << 8) | (pending.get(i) & 0xFF);
            }
            w.printf("%08x  %-10s  .word 0x%08x%n", at, hexList(pending), v);
        } else {
            for (int i = 0; i < pending.size(); i++) {
                w.printf("%08x  %02x          .byte 0x%02x%n", at + i, pending.get(i) & 0xFF,
                    pending.get(i) & 0xFF);
            }
        }
        pending.clear();
    }

    private static String hex(byte[] bytes) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < Math.min(bytes.length, 4); i++) {
            sb.append(String.format("%02x", bytes[i] & 0xFF));
        }
        return bytes.length > 4 ? sb + "…" : sb.toString();
    }

    private static String hexList(List<Byte> bytes) {
        StringBuilder sb = new StringBuilder();
        for (byte b : bytes) {
            sb.append(String.format("%02x", b & 0xFF));
        }
        return sb.toString();
    }
}
