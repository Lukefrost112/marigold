// What an agent is doing while it thinks: another word every so often, so you see at a glance that it goes on.
const WORDS = `Pondering Mulling Puzzling Musing Brewing Simmering Marinating Kneading Baking Percolating Whisking Stewing Fermenting Caramelizing
Blooming Sprouting Pollinating Budding Germinating Rooting Watering Pruning Photosynthesizing Composting Unfurling Ripening Grafting
Orbiting Drifting Gravitating Slingshotting Stargazing Eclipsing Precessing Wormholing Moonwalking Constellating
Tinkering Doodling Sketching Scribbling Whittling Weaving Knitting Crocheting Untangling Assembling Welding Soldering Calibrating Sharpening
Rummaging Meandering Moseying Wandering Sauntering Spelunking Sleuthing Snooping Foraging Beachcombing
Conjuring Daydreaming Hatching Scheming Plotting Philosophizing Hypothesizing Theorizing Overthinking Reticulating Extrapolating Recombobulating
Juggling Shuffling Noodling Waltzing Somersaulting Humming Yodeling Improvising Buffering Defragmenting`.split(/\s+/);
// And ones that don't exist: a beginning and an end that go together.
const HEADS = "Bl Cr Fl Gl Gr Pl Qu Sn Spl Squ Sw Thr Tw Wh Z".split(" ");
const TAILS = "ibbling izzling obbling oodling uffling umbling ompling".split(" ");
export const VERBS: string[] = [...new Set([...WORDS, ...HEADS.flatMap((h) => TAILS.map((e) => h + e))])].filter((w) => !/ood|Throb/.test(w) || /^(Noo|Doo|Snoo|Swoo|Twoo|Squoo|Zoo)/.test(w));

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
