// What an agent is doing while it thinks: another word every so often, so you see at a glance that it goes on.
const WORDS = `Pondering Mulling Puzzling Musing Brewing Simmering Marinating Kneading Baking Percolating Whisking Stewing Fermenting Caramelizing
Blooming Sprouting Pollinating Budding Germinating Rooting Watering Pruning Photosynthesizing Composting Unfurling Ripening Grafting
Orbiting Drifting Gravitating Slingshotting Stargazing Eclipsing Precessing Wormholing Moonwalking Constellating
Tinkering Doodling Sketching Scribbling Whittling Weaving Knitting Crocheting Untangling Assembling Welding Soldering Calibrating Sharpening
Rummaging Meandering Moseying Wandering Sauntering Spelunking Sleuthing Snooping Foraging Beachcombing
Conjuring Daydreaming Hatching Scheming Plotting Philosophizing Hypothesizing Theorizing Overthinking Reticulating Extrapolating Recombobulating
Juggling Shuffling Noodling Waltzing Somersaulting Humming Yodeling Improvising Buffering Defragmenting`.split(/\s+/);
// And ones that don't exist: a beginning and an end that go together.
const HEADS = "Bl Br Cr Dr Fl Fr Gl Gr Pl Qu Scr Sk Sl Sm Sn Spl Spr Squ St Str Sw Thr Tr Tw Wh Z".split(" ");
const TAILS = "ibbling izzling obbling oodling uffling umbling ompling addling immering indling umpling inkling".split(" ");
// And ones that nearly do: a known word, done in a way of its own.
const HOW = ["Over", "Micro", "Hyper", "Re", "Cross", "Under"];
const BASES = WORDS.filter((w) => /^(Pond|Brew|Simm|Knead|Whisk|Prun|Orbit|Drift|Grav|Tink|Dood|Sketch|Weav|Knit|Assem|Weld|Sold|Calib|Forag|Hatch|Plot|Theor|Extrap|Jugg|Shuff|Nood|Waltz|Humm|Buff|Improv)/.test(w));
export const VERBS: string[] = [...new Set([...WORDS, ...HEADS.flatMap((h) => TAILS.map((e) => h + e)), ...HOW.flatMap((h) => BASES.map((w) => h + w.toLowerCase()))])].filter((w) => !/ood|Throb/.test(w) || /^(Noo|Doo|Snoo|Swoo|Twoo|Squoo|Zoo)/.test(w));

const EACH = 20_000;
/** The word for whoever `of` is, `since` when it works: the same one wherever it is shown, and not the same again for long. */
export function verb(of: string, since: number | null, now: number): string {
  let h = Math.floor((since ?? 0) / 1000);
  for (const c of of) h = (Math.imul(h, 31) + c.codePointAt(0)!) >>> 0;
  const n = Math.max(0, Math.floor((now - (since ?? 0)) / EACH));
  // A step that shares no factor with how many there are goes through all of them before one comes back.
  return VERBS[(h + n * 89) % VERBS.length]!;
}

/** What it says it does; where that is only that it thinks, a word instead. */
export const lively = (activity: string, of: string, since: number | null, now: number): string =>
  /^(Thinking\b.*)?$/.test(activity) ? `${verb(of, since, now)}…` : activity;

/** The bigger pictures beside the word, each a strip like the orbit's (scripts/shapes.mjs). */
export const SHAPES = ["globe", "cube", "helix", "ring", "wave", "bloom"] as const;
/** Another one each minute, and not the same in every session. */
export function shape(of: string, now: number): (typeof SHAPES)[number] {
  let h = Math.floor(now / 60_000);
  for (const c of of) h += c.codePointAt(0)!;
  return SHAPES[h % SHAPES.length]!;
}
