//! Golden test of the Gumbel search (roadmap 4.3, `docs/plans/single-game-threads.md`
//! §5 test 1): every [`GumbelReport`] field, hashed bit for bit, for a fixed
//! set of searches. The expected hashes were computed on the code *before*
//! the persistent-forest refactor and must stay exactly as they are through
//! it: with one thread, below the node cap, the forest reproduces the old
//! single-arena search byte for byte.
//!
//! Everything here is deterministic (fixed nodes, fixed seeds, stateless
//! [`HashEval`] / [`FixedVerdict`] evaluators, no clock), so any difference is
//! a change of behaviour, never noise.

use super::reuse_tests::{FixedVerdict, HashEval};
use super::tests::{repetition_solver_child_key, repetition_solver_fixture};
use super::*;
use tk_core::{Budget, Color, Position, Ruleset};

/// FNV-1a over `u64` words: a stable hash (unlike `DefaultHasher`, whose
/// algorithm the standard library does not promise) so the constants below
/// stay valid across toolchains.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn word(&mut self, w: u64) {
        for byte in w.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn report(&mut self, r: &GumbelReport) {
        self.word(u64::from(r.best_move.raw()));
        self.word(r.policy_target.len() as u64);
        for &(mv, p) in &r.policy_target {
            self.word(u64::from(mv.raw()));
            self.word(u64::from(p.to_bits()));
        }
        self.word(r.policy_logits.len() as u64);
        for &(mv, l) in &r.policy_logits {
            self.word(u64::from(mv.raw()));
            self.word(u64::from(l.to_bits()));
        }
        self.word(u64::from(r.root_value.to_bits()));
        self.word(u64::from(r.best_value.to_bits()));
        self.word(r.visits.len() as u64);
        for &(mv, v) in &r.visits {
            self.word(u64::from(mv.raw()));
            self.word(u64::from(v));
        }
        self.word(r.nodes);
        self.word(r.carried_visits);
    }
}

/// A Gumbel-only searcher on `threads` threads, every evaluator made by
/// `make`; with more than one thread, even a tiny phase runs threaded
/// (`with_min_parallel_phase_sims_for_test(0)`), so the cases below really
/// exercise the pool.
pub(super) fn gumbel_searcher<E: LeafEvaluator + Send>(
    threads: usize,
    make: impl Fn() -> E,
) -> MctsSearcher<E> {
    let searcher = MctsSearcher::for_gumbel(make());
    if threads > 1 {
        searcher
            .with_helpers((1..threads).map(|_| make()).collect())
            .with_min_parallel_phase_sims_for_test(0)
    } else {
        searcher
    }
}

/// A position reached by `plies` random legal moves from the initial one
/// (stopping early at the last non-terminal position of the playout).
fn playout(rs: &Ruleset, seed: u64, plies: usize) -> Position {
    let mut rng = Xorshift64::new(seed);
    let mut pos = Position::initial(rs);
    for _ in 0..plies {
        let legal = pos.legal_move_list(rs);
        let mut next = pos;
        let _ = next.make_move(rs, legal[rng.below(legal.len() as u32) as usize]);
        if next.is_terminal(rs).is_some() {
            break;
        }
        pos = next;
    }
    pos
}

/// Option sets exercised: plain, with `normalise_q` and a `c_base`.
fn option_sets(root_simulations: u32) -> Vec<GumbelOptions> {
    let mut with_norm = gumbel_opts(root_simulations, 16);
    with_norm.normalise_q = true;
    with_norm.c_base = Some(19652.0);
    vec![
        gumbel_opts(root_simulations, 8),
        gumbel_opts(root_simulations, 3),
        with_norm,
    ]
}

/// Fresh `search_gumbel` calls: several positions, rulesets, node budgets and
/// option sets.
fn fresh_searches(threads: usize) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for (rs_name, rs) in [
        ("kazakh", Ruleset::kazakh()),
        ("bestemshi", Ruleset::bestemshi()),
    ] {
        for (label, seed, plies) in [
            ("start", 0u64, 0usize),
            ("ply12", 11, 12),
            ("ply40", 12, 40),
            ("ply90", 13, 90),
            ("ply140", 14, 140),
            ("ply400", 15, 400),
        ] {
            let pos = if plies == 0 {
                Position::initial(&rs)
            } else {
                playout(&rs, seed, plies)
            };
            for nodes in [64u32, 2000] {
                for (oi, opts) in option_sets(64).iter().enumerate() {
                    let mut searcher = gumbel_searcher(threads, || HashEval);
                    let report = searcher.search_gumbel(
                        &pos,
                        &rs,
                        &[],
                        Budget::nodes(u64::from(nodes)),
                        opts,
                        u64::from(nodes) + oi as u64,
                    );
                    let mut h = Fnv::new();
                    h.report(&report);
                    out.push((format!("fresh/{rs_name}/{label}/n{nodes}/o{oi}"), h.0));
                }
            }
        }
    }
    out
}

/// A game of 20 searched moves with tree reuse (`AzAgent`'s own call
/// pattern: `search_gumbel_resumable` with the previous session): `reply`
/// picks the opponent's answer, either the searcher's own choice (depth-1
/// reuse) or a random legal move (depth-2 reuse).
fn reuse_game(rs: &Ruleset, random_replies: bool, nodes: u64, threads: usize) -> u64 {
    let opts = gumbel_opts(64, 8);
    let mut searcher = gumbel_searcher(threads, || HashEval);
    let mut rng = Xorshift64::new(77);
    let mut pos = Position::initial(rs);
    let mut session: Option<GumbelSession> = None;
    let mut h = Fnv::new();
    for step in 0..20u64 {
        let (report, new_session) = searcher.search_gumbel_resumable(
            &pos,
            rs,
            &[],
            Budget::nodes(nodes),
            &opts,
            100 + step,
            session.take(),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        h.report(&report);
        let new_session = new_session.expect("a non-terminal root returns a session");
        h.word(new_session.node_count() as u64);
        session = Some(new_session);
        let _ = pos.make_move(rs, report.best_move);
        if pos.is_terminal(rs).is_some() {
            break;
        }
        if random_replies {
            let legal = pos.legal_move_list(rs);
            let _ = pos.make_move(rs, legal[rng.below(legal.len() as u32) as usize]);
            if pos.is_terminal(rs).is_some() {
                break;
            }
        }
    }
    h.0
}

/// A session continued three times with node budgets, then once more after a
/// nodes budget of a different size.
fn continue_chain(rs: &Ruleset, pos: &Position, m: usize, threads: usize) -> u64 {
    let opts = gumbel_opts(64, m);
    let mut searcher = gumbel_searcher(threads, || HashEval);
    let (report, session) = searcher.search_gumbel_resumable(
        pos,
        rs,
        &[],
        Budget::nodes(200),
        &opts,
        9,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    let mut session = session.expect("session");
    let mut h = Fnv::new();
    h.report(&report);
    h.word(session.node_count() as u64);
    for n in [200u64, 500, 90, 1500] {
        let (report, next) = searcher.continue_gumbel_session(
            session,
            Budget::nodes(n),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        h.report(&report);
        h.word(next.node_count() as u64);
        session = next;
    }
    h.0
}

/// Everything the golden test covers, as `(label, hash)` pairs, searched on
/// `threads` threads.
pub(super) fn all_cases(threads: usize) -> Vec<(String, u64)> {
    let mut out = fresh_searches(threads);

    let rs = Ruleset::kazakh();
    out.push((
        "reuse/depth1/n300".into(),
        reuse_game(&rs, false, 300, threads),
    ));
    out.push((
        "reuse/depth2/n300".into(),
        reuse_game(&rs, true, 300, threads),
    ));
    out.push((
        "reuse/depth2/n40".into(),
        reuse_game(&rs, true, 40, threads),
    ));
    let bs = Ruleset::bestemshi();
    out.push((
        "reuse/bestemshi/depth1".into(),
        reuse_game(&bs, false, 200, threads),
    ));

    let start = Position::initial(&rs);
    out.push((
        "continue/start/m8".into(),
        continue_chain(&rs, &start, 8, threads),
    ));
    out.push((
        "continue/ply40/m3".into(),
        continue_chain(&rs, &playout(&rs, 12, 40), 3, threads),
    ));

    // The repetition fixture: two legal moves, one of them an already-seen
    // position (history), the other a proven win for the opponent.
    let rep_pos = repetition_solver_fixture(&rs);
    let repeated = repetition_solver_child_key(&rs, &rep_pos);
    for (label, history) in [("history", vec![repeated]), ("no-history", Vec::new())] {
        for nodes in [64u64, 500] {
            let mut searcher = gumbel_searcher(threads, || HashEval);
            let report = searcher.search_gumbel(
                &rep_pos,
                &rs,
                &history,
                Budget::nodes(nodes),
                &gumbel_opts(64, 2),
                3,
            );
            let mut h = Fnv::new();
            h.report(&report);
            out.push((format!("repetition/{label}/n{nodes}"), h.0));
        }
    }

    // A proof found by backpropagation, three plies down: only the exact
    // result can pick a winning move over the evaluator's pessimism.
    let fw_pits = [1, 0, 0, 1, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let fw_pos = Position::from_parts(&rs, &fw_pits, [80, 75], [0, 0], Color::White, 2);
    for nodes in [64u64, 500, 3000] {
        let mut searcher = gumbel_searcher(threads, || FixedVerdict { white_value: -0.99 });
        let report = searcher.search_gumbel(
            &fw_pos,
            &rs,
            &[],
            Budget::nodes(nodes),
            &gumbel_opts(64, 8),
            1,
        );
        let mut h = Fnv::new();
        h.report(&report);
        out.push((format!("proof/fixed-verdict/n{nodes}"), h.0));
    }
    out
}

/// The hashes of [`all_cases`], computed on the single-arena search that
/// preceded the forest. Never edit these to make a refactor pass.
///
/// Recomputed on 2026-10-06 for the in-tree repetition parity fix
/// (`RepetitionAncestors` records the odd-distance ancestors, ADR 0023
/// addendum 2026-10-06):
/// only the three `fresh/bestemshi/ply140/n2000` cases met an in-tree
/// repetition (23 matches each, none in any other case) and changed.
/// Everything else still predates the forest.
///
/// Recomputed on 2026-10-07 for the terminal-value decision (roadmap 1.14):
/// real terminals are valued by the game result (+1/-1/0) instead of the
/// scaled stone margin, so every case that meets a real terminal in its tree
/// changed (and, with it, the proofs it feeds); the cases that kept their
/// hash never reached one.
pub(super) const EXPECTED: &[(&str, u64)] = &[
    ("fresh/kazakh/start/n64/o0", 0x3d3705f2fbc99298),
    ("fresh/kazakh/start/n64/o1", 0x8db2a99d566cbcb8),
    ("fresh/kazakh/start/n64/o2", 0xc8c5bf3d42d38b21),
    ("fresh/kazakh/start/n2000/o0", 0x8dadb1dd326ba8e7),
    ("fresh/kazakh/start/n2000/o1", 0xe48346f6a18a1994),
    ("fresh/kazakh/start/n2000/o2", 0xd183f758dcdf9a8f),
    ("fresh/kazakh/ply12/n64/o0", 0x0649debfd260082b),
    ("fresh/kazakh/ply12/n64/o1", 0xb4a09f002cee80ed),
    ("fresh/kazakh/ply12/n64/o2", 0x47fbf4d190df7e28),
    ("fresh/kazakh/ply12/n2000/o0", 0x6d06a69cb42c98fa),
    ("fresh/kazakh/ply12/n2000/o1", 0x2fdd0a2ce8a71f26),
    ("fresh/kazakh/ply12/n2000/o2", 0xf36509ee32e40e96),
    ("fresh/kazakh/ply40/n64/o0", 0xbf462082e5f584a3),
    ("fresh/kazakh/ply40/n64/o1", 0x79a2cb991b0f3fb4),
    ("fresh/kazakh/ply40/n64/o2", 0xd0328de2eda4b336),
    ("fresh/kazakh/ply40/n2000/o0", 0xca0e28f31c0ddff7),
    ("fresh/kazakh/ply40/n2000/o1", 0x0868c1feb6eb33cc),
    ("fresh/kazakh/ply40/n2000/o2", 0x038250b7449354c9),
    ("fresh/kazakh/ply90/n64/o0", 0x1ff7042a8300c52c),
    ("fresh/kazakh/ply90/n64/o1", 0x1ff7042a8300c52c),
    ("fresh/kazakh/ply90/n64/o2", 0x72a8e7a2ff0016d9),
    ("fresh/kazakh/ply90/n2000/o0", 0x176a7b19b4b7e7e6),
    ("fresh/kazakh/ply90/n2000/o1", 0x176a7b19b4b7e7e6),
    ("fresh/kazakh/ply90/n2000/o2", 0x25e3623225a3757b),
    ("fresh/kazakh/ply140/n64/o0", 0xeca43bd679ee8024),
    ("fresh/kazakh/ply140/n64/o1", 0x0d00b706d81c5f8f),
    ("fresh/kazakh/ply140/n64/o2", 0xf64920ae5b90fc4b),
    ("fresh/kazakh/ply140/n2000/o0", 0x101ae4f524b51d65),
    ("fresh/kazakh/ply140/n2000/o1", 0x75c5e99c7b2e88b7),
    ("fresh/kazakh/ply140/n2000/o2", 0xcd007d94650dc625),
    ("fresh/kazakh/ply400/n64/o0", 0x2aa1774e4d32a820),
    ("fresh/kazakh/ply400/n64/o1", 0x2aa1774e4d32a820),
    ("fresh/kazakh/ply400/n64/o2", 0x5ccab16d5c0f361f),
    ("fresh/kazakh/ply400/n2000/o0", 0xb6690b2d3e6ecd3c),
    ("fresh/kazakh/ply400/n2000/o1", 0xd3ad95d1376511b2),
    ("fresh/kazakh/ply400/n2000/o2", 0x96c4115995c35c90),
    ("fresh/bestemshi/start/n64/o0", 0x2caa34792edde762),
    ("fresh/bestemshi/start/n64/o1", 0x0cde25b6f03150f5),
    ("fresh/bestemshi/start/n64/o2", 0xafe9f925a4a59e36),
    ("fresh/bestemshi/start/n2000/o0", 0xe9331751c916db75),
    ("fresh/bestemshi/start/n2000/o1", 0xbbb8e9906acbde71),
    ("fresh/bestemshi/start/n2000/o2", 0x921e4c978b949ebc),
    ("fresh/bestemshi/ply12/n64/o0", 0x6e3348bbe4c4421d),
    ("fresh/bestemshi/ply12/n64/o1", 0xb3efaba3efb4284b),
    ("fresh/bestemshi/ply12/n64/o2", 0x64a12212cf5ac466),
    ("fresh/bestemshi/ply12/n2000/o0", 0xd584216e93dc6e77),
    ("fresh/bestemshi/ply12/n2000/o1", 0x440164e90bb9ab53),
    ("fresh/bestemshi/ply12/n2000/o2", 0x9187053be4f472aa),
    ("fresh/bestemshi/ply40/n64/o0", 0xd740951e9d453efc),
    ("fresh/bestemshi/ply40/n64/o1", 0xe81d2a038301edfa),
    ("fresh/bestemshi/ply40/n64/o2", 0x086b95f047933614),
    ("fresh/bestemshi/ply40/n2000/o0", 0x31ad46f8fa9703c8),
    ("fresh/bestemshi/ply40/n2000/o1", 0x71f99fcfd8725206),
    ("fresh/bestemshi/ply40/n2000/o2", 0xd978f0eb8b40d58d),
    ("fresh/bestemshi/ply90/n64/o0", 0xab28bb2b8c174de0),
    ("fresh/bestemshi/ply90/n64/o1", 0xf28aa7c9d96049a9),
    ("fresh/bestemshi/ply90/n64/o2", 0x73b349ff9218edfa),
    ("fresh/bestemshi/ply90/n2000/o0", 0x1eda4bad3aac5d31),
    ("fresh/bestemshi/ply90/n2000/o1", 0xe0243fa62cb366f3),
    ("fresh/bestemshi/ply90/n2000/o2", 0x3576d2dcbc8aff26),
    ("fresh/bestemshi/ply140/n64/o0", 0x5cf7f9fa7f26ae9d),
    ("fresh/bestemshi/ply140/n64/o1", 0x5cf7f9fa7f26ae9d),
    ("fresh/bestemshi/ply140/n64/o2", 0x048aa7ac32f491eb),
    ("fresh/bestemshi/ply140/n2000/o0", 0xea3a95876698802c),
    ("fresh/bestemshi/ply140/n2000/o1", 0xea3a95876698802c),
    ("fresh/bestemshi/ply140/n2000/o2", 0xf7cc3b898ceda319),
    ("fresh/bestemshi/ply400/n64/o0", 0x8c3e319386dbe365),
    ("fresh/bestemshi/ply400/n64/o1", 0x5933dcc0310ae9a7),
    ("fresh/bestemshi/ply400/n64/o2", 0x697d843be541bb38),
    ("fresh/bestemshi/ply400/n2000/o0", 0x844eb082a0977722),
    ("fresh/bestemshi/ply400/n2000/o1", 0xabb1f2bc75a7c163),
    ("fresh/bestemshi/ply400/n2000/o2", 0xf4705b1ee96ea59c),
    ("reuse/depth1/n300", 0x6a92b845f8052171),
    ("reuse/depth2/n300", 0x576d9ef51e6d959c),
    ("reuse/depth2/n40", 0xa989730d29adcdc3),
    ("reuse/bestemshi/depth1", 0x47d410911c0ee70f),
    ("continue/start/m8", 0x54a0170d8d1a1265),
    ("continue/ply40/m3", 0x4e3515bfcc685818),
    ("repetition/history/n64", 0x23f0186b4ffb54a7),
    ("repetition/history/n500", 0xad2abf0d93e18f30),
    ("repetition/no-history/n64", 0x272e5817d2477b89),
    ("repetition/no-history/n500", 0x549bcce8b7686d6f),
    ("proof/fixed-verdict/n64", 0x46eca99bf9ad568e),
    ("proof/fixed-verdict/n500", 0xcf3dac86f469bcd2),
    ("proof/fixed-verdict/n3000", 0x7d19c8d9ebb0370d),
];

#[test]
fn gumbel_reports_match_the_golden_hashes() {
    let actual = all_cases(1);
    assert_eq!(actual.len(), EXPECTED.len(), "the set of cases changed");
    for ((label, hash), &(exp_label, exp_hash)) in actual.iter().zip(EXPECTED) {
        assert_eq!(label, exp_label, "the set of cases changed");
        assert_eq!(*hash, exp_hash, "golden hash differs for {label}");
    }
}

// ---------------------------------------------------------------------------
// Roadmap 4.8 (lazy children): extra identity cases, recorded on the eager-
// children tree *before* the lazy-edge change. They add what `all_cases` does
// not reach: larger budgets (up to 20,000 simulations), the plain UCT/PUCT
// search, a three-move reuse chain at 20,000 simulations and the forced-win
// fixture at 20,000.

/// Hash of a plain search's [`MctsReport`], bit for bit.
fn plain_report_hash(r: &MctsReport) -> u64 {
    let mut h = Fnv::new();
    h.word(u64::from(r.best_move.raw()));
    h.word(u64::from(r.root_value.to_bits()));
    h.word(r.visits.len() as u64);
    for &(mv, v) in &r.visits {
        h.word(u64::from(mv.raw()));
        h.word(u64::from(v));
    }
    h.word(r.pv.len() as u64);
    for mv in &r.pv {
        h.word(u64::from(mv.raw()));
    }
    h.word(r.nodes);
    h.word(u64::from(r.depth));
    h.0
}

/// `steps` consecutive reuse searches of `nodes` simulations (the opponent
/// answers randomly, so the next root is a depth-2 descendant), hashed.
fn reuse_chain(rs: &Ruleset, nodes: u64, steps: u64, threads: usize) -> u64 {
    let opts = gumbel_opts(64, 8);
    let mut searcher = gumbel_searcher(threads, || HashEval);
    let mut rng = Xorshift64::new(5);
    let mut pos = playout(rs, 12, 30);
    let mut session: Option<GumbelSession> = None;
    let mut h = Fnv::new();
    for step in 0..steps {
        let (report, new_session) = searcher.search_gumbel_resumable(
            &pos,
            rs,
            &[],
            Budget::nodes(nodes),
            &opts,
            200 + step,
            session.take(),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        h.report(&report);
        let new_session = new_session.expect("a non-terminal root returns a session");
        h.word(new_session.node_count() as u64);
        session = Some(new_session);
        let _ = pos.make_move(rs, report.best_move);
        if pos.is_terminal(rs).is_some() {
            break;
        }
        let legal = pos.legal_move_list(rs);
        let _ = pos.make_move(rs, legal[rng.below(legal.len() as u32) as usize]);
        if pos.is_terminal(rs).is_some() {
            break;
        }
    }
    h.0
}

/// The extra identity cases, searched on `threads` threads (the plain search
/// is single-threaded whatever `threads` says).
pub(super) fn extra_cases(threads: usize) -> Vec<(String, u64)> {
    let rs = Ruleset::kazakh();
    let positions = [
        ("start", Position::initial(&rs)),
        ("ply40", playout(&rs, 12, 40)),
        ("ply140", playout(&rs, 14, 140)),
        ("ply400", playout(&rs, 15, 400)),
    ];
    let mut out = Vec::new();
    for (label, pos) in &positions {
        for nodes in [1000u64, 20_000] {
            let mut searcher = gumbel_searcher(threads, || HashEval);
            let report = searcher.search_gumbel(
                pos,
                &rs,
                &[],
                Budget::nodes(nodes),
                &gumbel_opts(64, 8),
                nodes + 1,
            );
            let mut h = Fnv::new();
            h.report(&report);
            out.push((format!("extra/gumbel/{label}/n{nodes}"), h.0));
        }
        for nodes in [64u64, 1000, 20_000] {
            let mut searcher = MctsSearcher::new(
                HashEval,
                MctsOptions {
                    selection: Selection::Puct {
                        c_puct: 1.5,
                        c_base: None,
                    },
                },
            );
            let report = searcher.search(pos, &rs, &[], Budget::nodes(nodes));
            out.push((
                format!("extra/plain/{label}/n{nodes}"),
                plain_report_hash(&report),
            ));
        }
    }
    for nodes in [1000u64, 20_000] {
        out.push((
            format!("extra/reuse-chain/n{nodes}"),
            reuse_chain(&rs, nodes, 3, threads),
        ));
    }
    let fw_pits = [1, 0, 0, 1, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let fw_pos = Position::from_parts(&rs, &fw_pits, [80, 75], [0, 0], Color::White, 2);
    for nodes in [1000u64, 20_000] {
        let mut searcher = gumbel_searcher(threads, || FixedVerdict { white_value: -0.99 });
        let report = searcher.search_gumbel(
            &fw_pos,
            &rs,
            &[],
            Budget::nodes(nodes),
            &gumbel_opts(64, 8),
            1,
        );
        let mut h = Fnv::new();
        h.report(&report);
        out.push((format!("extra/proof/n{nodes}"), h.0));
    }
    out
}

/// The hashes of [`extra_cases`], recorded on the eager-children tree before
/// roadmap 4.8. Never edit these to make a refactor pass.
pub(super) const EXPECTED_EXTRA: &[(&str, u64)] = &[
    ("extra/gumbel/start/n1000", 0x8172e61f60a59b7a),
    ("extra/gumbel/start/n20000", 0xaf1c3430865cc624),
    ("extra/plain/start/n64", 0x75f90b5df9ce473b),
    ("extra/plain/start/n1000", 0x9f650056a8d111a2),
    ("extra/plain/start/n20000", 0xa1293bb34e7f4e52),
    ("extra/gumbel/ply40/n1000", 0x67b45faf2d5d4c96),
    ("extra/gumbel/ply40/n20000", 0x51e26afd3c21ed18),
    ("extra/plain/ply40/n64", 0xd89c9a161378d7a3),
    ("extra/plain/ply40/n1000", 0xefe5d3022592d213),
    ("extra/plain/ply40/n20000", 0x2dc7ff2147c33a88),
    ("extra/gumbel/ply140/n1000", 0x001cfcb779dc03fd),
    ("extra/gumbel/ply140/n20000", 0xf886ecaa4969bbf5),
    ("extra/plain/ply140/n64", 0xcb59762213846ad8),
    ("extra/plain/ply140/n1000", 0x94bd2dd63fdcd175),
    ("extra/plain/ply140/n20000", 0x39eaac13776ac70e),
    ("extra/gumbel/ply400/n1000", 0xe382b09925e77b54),
    ("extra/gumbel/ply400/n20000", 0xfce38b65b9152222),
    ("extra/plain/ply400/n64", 0x72dbfa06e4a9a920),
    ("extra/plain/ply400/n1000", 0x0c73ba32d2fdca26),
    ("extra/plain/ply400/n20000", 0x9524d5a4fe5563e5),
    ("extra/reuse-chain/n1000", 0xd1f55c57826cfb53),
    ("extra/reuse-chain/n20000", 0x328c321b506ffc42),
    ("extra/proof/n1000", 0x41607ee389a31f07),
    ("extra/proof/n20000", 0xb1627182abc981aa),
];

#[test]
fn extra_cases_match_the_recorded_hashes_at_one_and_four_threads() {
    for threads in [1, 4] {
        let actual = extra_cases(threads);
        if EXPECTED_EXTRA.is_empty() {
            for (label, hash) in &actual {
                eprintln!("    (\"{label}\", {hash:#018x}),");
            }
            panic!("record the hashes above");
        }
        assert_eq!(
            actual.len(),
            EXPECTED_EXTRA.len(),
            "the set of cases changed"
        );
        for ((label, hash), &(exp_label, exp_hash)) in actual.iter().zip(EXPECTED_EXTRA) {
            assert_eq!(label, exp_label, "the set of cases changed");
            assert_eq!(
                *hash, exp_hash,
                "hash differs for {label} at {threads} threads"
            );
        }
    }
}
