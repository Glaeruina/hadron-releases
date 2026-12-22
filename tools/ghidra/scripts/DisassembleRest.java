// Désassemble tout ce qui reste d'inconnu dans les blocs nommés (outil Hadron).
//
// Image : FindPointedCode suit les panneaux et les papiers ; ici, on lit aussi les pages que
// personne n'indique. Pour l'ITCM (le décodeur vidéo VX, assembleur écrit à la main) : des
// suites de code atteintes seulement par une table ou après un `bl` que Ghidra croit sans
// retour. Les tables de sauts deviennent alors de fausses instructions (adresses 0x01FF…) :
// à reconnaître en lisant.
//
// Arguments : les noms des blocs (« itcm.text »). Usage : en -postScript d'analyzeHeadless avec
// -readOnly (rien n'est gardé dans le projet), avant DumpListing.java.
//@category Hadron

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.CodeUnit;
import ghidra.program.model.listing.Data;
import ghidra.program.model.mem.MemoryBlock;

public class DisassembleRest extends GhidraScript {
    @Override
    protected void run() throws Exception {
        for (String name : getScriptArgs()) {
            MemoryBlock block = currentProgram.getMemory().getBlock(name);
            if (block == null) {
                printerr("bloc absent : " + name);
                continue;
            }
            int count = 0;
            // Les tableaux que l'analyse a posés sur du code (un `byte[256]` sur deux prédicteurs
            // de l'ITCM) : effacés d'abord, pour être désassemblés comme le reste.
            for (Address at = block.getStart(); at.compareTo(block.getEnd()) < 0; ) {
                CodeUnit unit = currentProgram.getListing().getCodeUnitAt(at);
                if (unit instanceof Data && ((Data) unit).isArray()) {
                    currentProgram.getListing().clearCodeUnits(unit.getMinAddress(), unit.getMaxAddress(), false);
                }
                at = unit == null ? at.add(1) : unit.getMaxAddress().add(1);
            }
            // Un mot aligné encore inconnu : on y désassemble en ARM (le décodeur n'a pas de Thumb).
            for (Address at = block.getStart(); at.compareTo(block.getEnd()) < 0; at = at.add(4)) {
                CodeUnit unit = currentProgram.getListing().getCodeUnitAt(at);
                if (unit instanceof Data && !((Data) unit).isDefined()) {
                    DisassembleCommand cmd = new DisassembleCommand(new AddressSet(at, at.add(3)), null, false);
                    if (cmd.applyTo(currentProgram, monitor)) {
                        count++;
                    }
                }
            }
            println(name + " : " + count + " mots désassemblés");
        }
    }
}
