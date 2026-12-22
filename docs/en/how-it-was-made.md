# How it was made

Hadron is a **reimplementation**: new Rust code that loads the original game's data and reproduces its behavior. It is not a decompilation (source code that rebuilds the original program) and not a recompilation (the original machine code translated automatically). None of the original code is in this repository. I used AI to help me on the project.

## The loop

### 1. Read

The game's code was traced in Ghidra and in a disassembly made with dsd. Functions, variables and structure fields that were understood received a name and a one-line description. Those tables are my own work and are published: [names.csv](../../tools/disasm/names.csv) (about 7,900 names) and [structs.csv](../../tools/disasm/structs.csv). The disassembly and the pseudo-C they annotate belong to the game and are not.

What a routine does was then described in plain language in my notes, and the Rust was written from that description.

### 2. Probe

Reading code is not enough: it does not say which branch really runs, or in which order. More than 200 Lua scripts, in [tools/bizhawk-lua](../../tools/bizhawk-lua/README.md), run the original game in BizHawk (whose DS core is melonDS), press the buttons and write down what happens:

- **probes** answer one question: who writes this address, when, with which value;
- **recordings** keep everything a replay needs: inputs, random numbers, positions, states, sound requests, sprites, pictures.

Three small BizHawk plugins in C# go further: code coverage, a fingerprint of every frame, and the state of the sound chip at every write.

### 3. Replay

The recorded inputs are given to Hadron's simulation. It must reach the same state at every step, not only at the end: a fight that ends the same way by luck does not count.

### 4. Judge

Each comparison becomes an automated test, a *judge*. About 1,500 tests run on every change. When a judge is new, it is also shown a deliberate mistake, to make sure it can fail.

## Honesty rules

- Every statement in the notes says what it is about (the DS in general, or this game) and how it is known: from a source, confirmed by a numbered experiment, a hypothesis, or unknown.
- A hypothesis becomes a fact only with the experiment that proves it. Each of the 78 experiments had its protocol and results written down, including those that failed.
- Known differences are listed, not hidden: see [Fidelity](fidelity.md).

## What cannot be reproduced from this repository alone

The judges that compare Hadron with the original need the ROM and the recordings. You can bring the first. The second hold the game's memory and pictures, so they stay private; the scripts that made them are here, but they start from emulator states that are not. Without them, those tests are skipped and the others still run.
