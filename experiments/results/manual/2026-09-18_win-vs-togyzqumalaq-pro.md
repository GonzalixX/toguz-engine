# Win of our engine, autonomous, against TogyzQumalaq Pro (high level)

**One-line conclusion: a win, not a measurement.** Our engine, playing
autonomously (`az-gen7` network + opening book, 10 s per move), won a game
against the highest-level bot advertised by a commercial Togyzqumalaq app.
Gonza played the real game on the phone, but without deciding any move of his
own: he transcribed the rival bot's moves and the ones our engine decided
automatically (§1). It is the first complete game this project records against
a strong external rival, something Phase 6 left open
(`experiments/results/manual/2026-09-18_external-anchor-toguz-arena.md`), but
it is still **a single game, against a rival whose technique is not publicly
known**. None of this replaces a paired SPRT measurement.

- **Date:** 2026-09-18
- **Game:** `experiments/results/manual/2026-09-18_vs-togyzqumalaq-pro.tkn`
  (with its `.session.json` next to it)
- **Ruleset:** Kazakh (`kazakh`), 2×9 pits, 162 stones, threshold 82.
- **Result:** `1-0`, `Score 91:71`, `Termination threshold` (White, played by
  our engine, reaches 82 stones in its kazan first).
- **135 half-moves.**

## 1. What was played and how

Gonza played the real game in the app, with White declared as his colour, and
transcribed each of the bot's moves (Black) into the project's local interface
(the external-session mode of `tk-play serve`, the same mechanism used in the
attempt against Toguz Arena). In that mode, the colour Gonza declares as his
own **is played automatically by our own engine**, not by Gonza. It is in the
code, in the doc comment of `ExternalMeta::gonza_color`
(`apps/tk-play/src/session.rs`): "the colour Gonza plays online himself,
automatically played by our own engine". The test
`external_session_with_gonza_white_makes_the_engine_open`
(`apps/tk-play/tests/serve.rs`) confirms it, and this game's `.session.json`
records `"gonzaColor":"white"`. So it was the engine, not Gonza, that decided
autonomously the 68 White moves, with the Phase 5-6 champion network
(`az-gen7`) plus the versioned opening book
(`data/books/kazakh-az-gen7-book-fixed.tkb`), 10 s per move, **without
tablebases** (they are not present in this worktree). Gonza's role was limited
to transcribing on the phone the 67 moves of the app's bot and entering into
the local interface the moves the engine decided; he decided no move on his
own.

## 2. What it was played against

### 2.1. What was verified

The app is **TogyzQumalaq Pro**, by the publisher **Temir Dyussebayev**. The
official site is <https://togyzkumalak.kz/en/>, which links as its own both the
Android listing (<https://play.google.com/store/apps/details?id=com.togyzqumalaq.mobile>,
package `com.togyzqumalaq.mobile`) and the iOS one
(<https://apps.apple.com/kz/app/togyzqumalaq-pro/id6768343610>, version
1.1.39). The iOS rating is 5.0 over **only 13 ratings**: a sample that supports
nothing on its own. Take care not to confuse it with a different app,
**"TogyzQumalaq Online"** (`id6444885752`, developer Talgat Sabyrov), which is
not this one.

### 2.2. What was not verified

- **What technique its AI uses: unknown.** Neither the official site, nor the
  store listing, nor release notes say anything concrete. The site only
  promises "from beginner to master" (Kazakh: "жаңадан бастап шеберге дейін").
- **The number of levels and the name of the highest are not confirmed by any
  public source.** That there are four levels and that the highest is called
  "hard" is what Gonza says from the app, not something documented outside it.
  A screenshot of the level selector is pending.
  *Update 2026-10-10:* Gonza has reviewed the Togyzqumalaq apps of both stores
  and TogyzQumalaq Pro is the only one whose bot has four difficulty levels.
  That is why we assume it is the app of Zhussupova's article (§2.3), whose
  "level 4" her network did not manage to beat. It remains an observation of
  our own, not a public source, and the article does not name the app; the
  paper treats it as an explicit assumption (`docs/paper/draft.md` §7.6).
- Google Play downloads and reviews could not be read.
- **A public precedent was found** of someone who trained an AlphaZero-style
  architecture for this game and published a strength contrast against a
  commercial app, with important caveats that keep it from being equivalent to
  this, detailed in §2.3. Of the other public AlphaZero projects for
  Togyzqumalak already located
  (<https://huggingface.co/spaces/Eraly-ml/togyz-kumalak-alphazero>,
  <https://www.levinson.ai/games/togyz-kumalak>, and Toguz Arena
  (<https://toguzkumalak.com/about>, "AlphaZero-style neural networks and
  classical analysis" over 18.4 million positions)), none of these three
  publishes a strength contrast against a commercial app. Other open projects
  without a measurable agent: `github.com/yesetsissenov/togyz-kumalak` (HTML5,
  alpha-beta) and `github.com/zhasulan/gym-togyzkumalak` (Gym environment).

In short: **we do not know what we won against.** Neither the technique of its
AI nor the characterisation of its highest level has public backing. This does
not disqualify the result (it is a real game, against a real rival, on an
identifiable commercial platform) but it limits what can be said about it.

### 2.3. A precedent found, verified against the primary source

There is a public precedent of someone who trained an AlphaZero-style
architecture for Togyzqumalaq and measured its strength against a commercial
app: Dinara Zhussupova, "Applying Self-Play Reinforcement Learning to Kazakh
National Board Games: A Case Study on Togyzkumalak", *Journal of Problems in
Computer Science and Information Technologies*, vol. 4, no. 2, 2026,
pp. 3-13, DOI <https://doi.org/10.26577/jpcsit4220261> (article page:
<https://jpcsit.kaznu.kz/index.php/kaznu/article/view/198>). The author
belongs to the Institute of Mathematics and Mathematical Modeling, in Astana
(Kazakhstan). Code: <https://github.com/zhus-dika/togyz-qumalaq-agent>.

Verbatim quote from section 6.2 (p. 12):

> "To assess how the convolutional policy – value network used with MCTS
> translates into practical playing strength, we evaluated the final
> checkpoint against The Togyz Qumalaq mobile app. The MCTS agent
> consistently defeated levels 1–3 (as Bastaushy), while level 4 remains an
> open challenge. For context, the best DQN baseline reliably beats only
> levels 1–2, reflecting the limits of a flat MLP without spatial inductive
> bias."

Their architecture and compute: a convolutional network of 30 residual blocks,
256 channels, **41,100,362 trainable parameters**, `numMCTSSims = 300`, a
replay buffer of 200,000 examples, a 40-game promotion arena with a ≥60 %
threshold, on the `suragnair/alpha-zero-general` library. **172 hours** of
training on a GeForce RTX 4060 Max-Q/Mobile, 16 GB of RAM and 8 GB of GPU.

**The caveats, which are half the value of this; none can be omitted:**

1. **The article does not identify the app**, and that does not change: it
   says "The Togyz Qumalaq mobile app" and nothing more, with no publisher, no
   package identifier, no platform, no store link. The README of its repository
   links three different implementations (<https://iggamecenter.com>,
   <https://playok.com> and the Android package `kz.enu`, from the Eurasian
   National University), and **none** matches `com.togyzqumalaq.mobile`, the
   one Gonza played (§2.1). That said, **Gonza has checked on his own that no
   other application with that exact name exists** and, with that check in
   hand, **decides to assert it is the same app**. The full chain of evidence,
   hiding nothing: the article provides no identifier of its own; the
   identification rests entirely on Gonza's check, not on a published source.
   It is asserted, not left as an open doubt.
2. **"Bastaushy" is not a difficulty level**, although its literal translation
   ("beginner") sounds like one. It is the game's own term for whoever moves
   first; the article defines it in its §2.1: "Bastaushy (Beginner)" versus
   "Kostaushy (Continuer)". Their result for levels 1-3 was measured **always
   playing first**; there is no data on how they fared playing second.
3. **Their sentence on level 4 carries no figure.** "Remains an open
   challenge" is a line from the results discussion: it does not say whether
   they always lose, sometimes draw or did not test it in depth. No table, no
   number of games, no win rate against the app, unlike the detailed data they
   do publish against a random policy.

**The contrast that can be made, with those three caveats up front:** their
network has 41,100,362 parameters and 172 GPU hours behind it; ours has
**129,547** (317 times fewer parameters), and Phase 7's campaign was a few
hours on a GPU of the same class (also a laptop RTX 4060, a coincidence worth
noting because it makes the compute contrast more legible). On the axis that
does matter, the two tests are of the same kind: **an autonomous engine
against that app's levels**. Theirs, with those 41,100,362 parameters and 172 h
of GPU, reports level 4 as an "open challenge" (verbatim quote above). Ours,
with 129,547 parameters, won a complete game at level 4. It is consistent with
Phase 7's central conclusion, that the lever was the diversity of the
self-play data and not the network size (`docs/history/fase-7.md` §Closing),
but **it is not proof of it**: they are different projects, against apps that
on 2026-09-18 we believed to be different (since 2026-10-10 we assume it is the
same, see §2.2), with different methodologies. And above all, **we have not
played against their agent**: that our engine, also playing alone, achieved
what they report as an open challenge **does not show** that our approach is
better than theirs. They are independent tests, against a third party, with no
control of conditions, not a head-to-head between the two agents. A reader has
to leave this paragraph knowing exactly what can and cannot be concluded from
it.

A separate piece of context: it is, as far as has been located, the **only**
public project that publishes a strength evaluation against a commercial app of
this game, even if without figures for the highest level. That gives a measure
of how rare this kind of datum is in this domain.

## 3. What the analysis says

The analysis was done with `tk-play analyse` on the game's `.tkn`, with Phase
7's new champion network (`data/nets/kazakh/az-p7-gen6.onnx`) at `nodes=8000`
per position, warning threshold of 2 stones. Since no move was Gonza's
decision (§1), this table does not measure human obedience: it measures, move
by move, whether the engine that played each side chose the same as the engine
that analysed afterwards. White column: `az-gen7` with book, 10 s per move (the
engine that actually played the game) against `az-p7-gen6` without book and
with a node budget (the engine that analysed it afterwards, a considerably
stronger configuration). Black column: the app's bot against that same
analyser. They are two different configurations and one is considerably
stronger, so that they differ on half of White's moves is neither surprising
nor worrying:

| stretch | White: `az-gen7` (played) vs `az-p7-gen6` (analysed) | Black: app bot vs `az-p7-gen6` (analysed) |
| --- | --- | --- |
| opening (ply 1-30) | 66.7 % (10/15) | 46.7 % (7/15) |
| middlegame (31-80) | 60.0 % (15/25) | 24.0 % (6/25) |
| endgame (81-135) | 32.1 % (9/28) | 37.0 % (10/27) |
| **total** | **50.0 % (34/68)** | **34.3 % (23/67)** |

28 of the 135 moves were flagged for review (value difference above the
threshold). The evaluation from White's side was +48.5 after the first move,
+133 at ply 10, +159 at ply 30, and it **saturates** (|value| ≥ 161) from ply
63 onwards: 44 % of the game with the result, according to the engine,
practically decided.

**Essential warning about those values.** Since Phase 5, `az`'s value head
learns the game's **result** (win/loss), not a stone margin (ADR 0016 D2,
addendum "Pasos 6 y 7"). A value of ±162 means "result practically certain
according to the network", **not** "162 stones of advantage": the number
invites being read as stones and is not. The same applies to the intermediate
+48.5/+133/+159: same certainty scale, not stones.

Honest reading of the table, and the one that does hold: **in the middlegame,
the engine that played (`az-gen7`, White) agreed with the analyser 60.0 % of
the time, and the app's bot only 24.0 %.** It is the comparison that matters,
because it measures both players with the same yardstick (the analyser) and
does not depend on what Gonza decided, who decided nothing (§1). There, in the
middlegame, is where the two sides separate most and, by this reading, where
the game was decided. It is a reading of **one** game, over **28** flagged
moves, not a sample from which to draw a strength figure; and, since the two
configurations that played and analysed are not the same (previous paragraph),
neither the total 50.0 % nor the 34.3 % should be read as anyone's failure.

### On playing without tablebases

The game was played without `TbPath` loaded. The analysis suggests it did not
matter in this particular case: the value was already saturated from ply 63,
long before reaching the few-stone endgames covered by the generated tables
(`kazakh` `s = 0..7`, Phase 6 closing in `CLAUDE.md`). This is an
**observation from one game**, not a conclusion about the value of tablebases
in general: in a position that stays close until the end, their absence could
cost accuracy.

## 4. What this does NOT show

1. **It is not a strength measurement.** There is no Elo or confidence
   interval; the project itself has a protocol for that, P7-SPRT (ADR 0019,
   `docs/history/fase-7.md` §"The P7-SPRT protocol"), which demands hundreds of
   pairs before publishing a figure. A win is a traceable anecdote (complete
   game, app version, date), not a statistic.
2. **It is not a win over Zhussupova's agent (2026).** Our engine achieved what
   that work reports as an open challenge, and that is asserted (§2.3), but the
   two tests are independent, against a third party, with uncontrolled
   conditions and with the two engines never having faced each other. "We
   achieved what they report as not achieved" is defensible; "we are stronger
   than their agent" is not measured.
3. **We do not know what was won against.** Without the rival AI's technique or
   its highest level characterised in any public source (§2.2), one cannot say
   "we beat level X" with more backing than what the app claims about itself.
4. **It is not a valid contrast of the value of tablebases**: that playing
   without them made no difference here says nothing about positions where they
   would matter.

## 5. What it would take for this to show something

Several games, not one; alternate colours (here the engine always played White,
because Gonza declared it so when opening the session, §1); if possible without
move-by-move manual transcription (it has not been investigated whether the app
admits some programmatic channel, which would take Gonza out as an
intermediary); and a screenshot of the level selector to know which level was
played, not only under what name.

In addition, there is now an obvious comparison still to be done: this game was
won with `az-gen7`, Phase 6's champion. Phase 7 produced `az-p7-gen6`, which
beats `az-gen7` by **+162.3 Elo [+144.9, +180.5]** at fixed N
(`experiments/log/2026-09-18-phase7-blockE-three-publishable-measurements.md`
§"Phase 7 — Block E"). This game's result was achieved with the **old**
network; repeating the experiment with `az-p7-gen6`, several times and
alternating colour, is the obvious next experiment and is what would turn this
into a measurement and not a game.

None of this is planned or promised: it is noted as what would be needed, not
as committed work.
