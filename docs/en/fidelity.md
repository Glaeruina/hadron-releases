# Fidelity

Each part of the game has a level:

| Level | Meaning |
|---|---|
| **L0** | identical to a recording of the original, step by step, down to the bit or the pixel |
| **L1** | a measured difference, under a written limit |
| **L2** | looks or sounds the same side by side |

L0 is a statement about **what was recorded**. It does not mean that every possible situation was compared.

## Where it stands

| Area | Level |
|---|---|
| Battles: movement, weapons, damage, opponent AI, launch, ending | L0 |
| The 274 parts, each one equipped and recorded in the original | L0 |
| Battle picture, both screens | L0 on the recorded scenes |
| Adventure: scripts, the 181 maps, the story | L0 on the logic; pictures identical except for the listed frames |
| Garage, menus, title screen, saves | L0, same remark |
| Side modes, movies, credits, post-game | L0, same remark |
| Sound: which sounds, when, with which settings | L0 |
| Sound: the final waveform | L1 to L2: the timing inside a frame is not exactly the console's |

## Known differences

- **The console's loading hitches are not reproduced.** The DS freezes or repeats frames while it loads; Hadron does not. This is a choice.
- **A few recorded pictures differ**, usually by one frame during a transition: for example 69 out of 18,080 in *Polish Robo*, 41 in the missions, 43 in the cleaning contest, 32 in survival, 74 in one post-game scene. Most have a known cause, some do not.
- **One wall of the player's house was fixed**: a row of floor under the chairs was blocked by mistake in the original map.
- **Some branches were read in the code but never seen in a recording**, such as a double knockout in the same step.

The reference is BizHawk with the melonDS core, not a real console. Where melonDS itself differs from the hardware, so does Hadron.

## Not done

The online and wireless features have not been worked on: they were not the goal of the project. They may come one day.

## Bugs

The tests only see what was recorded, and I may have missed glitches or bugs. Reports are welcome in the [issues](https://github.com/Glaeruina/hadron-releases/issues).
