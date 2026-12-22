// Range le programme ARM7 aux adresses où il tourne, avant l'analyse de Ghidra (outil Hadron).
//
// Image : le fichier arm7.bin est un carton de déménagement. Au démarrage, le petit code du
// début (crt0) déballe deux paquets et les pose chacun dans une autre pièce de la mémoire.
// Ce script fait le déménagement à l'avance, pour que Ghidra voie chaque instruction à
// l'adresse où le processeur l'exécute vraiment.
//
// Détail [DS][COMMUNAUTÉ] (NitroSDK, crt0 de l'ARM7) : le code de démarrage lit trois mots :
// début et fin de la liste des modules, puis l'endroit du fichier où commencent leurs octets.
// Chaque entrée de la liste fait 12 octets : adresse de destination, taille, taille du bss
// (mémoire mise à zéro après le module). Les modules se suivent dans le fichier.
// [CRA] lu dans le code (2026-11-19) : ces trois mots sont en 0x02380198 dans la ROM USA
// (constante chargée par 0x02380100) ; les deux modules remplissent le fichier au bit près.
//
// Argument facultatif : l'adresse de ces trois mots (défaut 0x02380198).
// Usage : en -preScript d'analyzeHeadless, après un import BinaryLoader à 0x02380000
// (voir tools/disasm/README.md). N'écrit que dans le projet Ghidra temporaire.
//@category Hadron

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;

public class Arm7Layout extends GhidraScript {
    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        long params = args.length > 0 ? Long.decode(args[0]) : 0x02380198L;
        Memory memory = currentProgram.getMemory();

        // Les trois mots du code de démarrage (getInt lit en petit-boutiste, comme la DS).
        long listStart = getInt(toAddr(params)) & 0xFFFFFFFFL;
        long listEnd = getInt(toAddr(params + 4)) & 0xFFFFFFFFL;
        long source = getInt(toAddr(params + 8)) & 0xFFFFFFFFL;
        println(String.format("liste des modules %08x..%08x, octets à partir de %08x",
            listStart, listEnd, source));

        long cursor = source;
        int index = 0;
        for (long entry = listStart; entry < listEnd; entry += 12, index++) {
            long dest = getInt(toAddr(entry)) & 0xFFFFFFFFL;
            long size = getInt(toAddr(entry + 4)) & 0xFFFFFFFFL;
            long bss = getInt(toAddr(entry + 8)) & 0xFFFFFFFFL;
            // On recopie les octets du module dans un nouveau bloc, à son adresse d'exécution.
            byte[] bytes = getBytes(toAddr(cursor), (int) size);
            String name = String.format("arm7_%08x", dest);
            MemoryBlock block = memory.createInitializedBlock(name, toAddr(dest), size,
                (byte) 0, monitor, false);
            block.setExecute(true);
            block.setWrite(true);
            memory.setBytes(toAddr(dest), bytes);
            if (bss > 0) {
                // Le bss n'a pas d'octets dans le fichier : un bloc sans contenu suffit,
                // pour que les accès à ces variables tombent dans une mémoire connue.
                memory.createUninitializedBlock(name + "_bss", toAddr(dest + size), bss, false);
            }
            println(String.format("module %d : fichier +%x, %x octets -> %08x (bss %x)",
                index, cursor - 0x02380000L, size, dest, bss));
            cursor += size;
        }

        // Le carton vide : on ne garde du bloc importé que le code de démarrage.
        MemoryBlock imported = memory.getBlock(toAddr(0x02380000L));
        memory.split(imported, toAddr(source));
        memory.removeBlock(memory.getBlock(toAddr(source)), monitor);
        memory.getBlock(toAddr(0x02380000L)).setName("arm7_crt0");

        // Point d'entrée de l'ARM7 (en-tête de la ROM, 0x034 : 0x02380000).
        Address entry = toAddr(0x02380000L);
        currentProgram.getSymbolTable().addExternalEntryPoint(entry);
        disassemble(entry);
    }
}
