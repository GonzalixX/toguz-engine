# Graph Report - toguz  (2026-09-21)

## Corpus Check
- Large corpus: 526 files · ~600,814 words. Semantic extraction will be expensive (many Claude tokens). Consider running on a subfolder.

## Summary
- 4739 nodes · 11150 edges · 214 communities (193 shown, 21 thin omitted)
- Extraction: 97% EXTRACTED · 3% INFERRED · 0% AMBIGUOUS · INFERRED: 327 edges (avg confidence: 0.86)
- Token cost: 1,498,005 input · 0 output

## Community Hubs (Navigation)
- Eval Dataset Building
- AlphaZero Agent & Book
- tk-play HTTP Server
- ADRs: Arena, TKP, Tablebase, NNUE, Gumbel
- AZ Training Dataset Tests
- NNUE Training Dataset
- Core Game & TKN Parsing
- tk-play Serve Tests
- Champion Agent & Assets
- Self-play Dataset Format
- Gumbel MCTS Session Tests
- Arena Tournament & Agents
- Tablebase Canonical Index
- PlayStrategy Bot Tests
- Core Rules & Sowing
- tk-play Frontend Board JS
- tk-play View Layer JS
- Agent Spec & AB Variants
- AZ Train Stats Tests
- tk-play API JSON
- Self-play Binary
- TKP Protocol Server
- tk-tools CLI
- tk-play Frontend API JS
- AlphaZero TKP Bridge
- Arena Test Agents
- Arena Reporting
- Tablebase File Format
- tk-play Asset Discovery
- Arena Elo Statistics
- Core Color & Move Parsing
- NNUE Dataset Format
- TKP Engine Process Spawn
- Clock Budget
- Gumbel Search Report
- Core Move Notation
- tk-play Session Engine Handle
- tk-arena-cli Binary
- Arena Referee
- tk-play Asset Serving
- Bridge Opponent Position
- tkformats Dataset Tests
- PlayStrategy Bot Engine Restart
- ORT Thread Scaling Bench
- Search Transposition Table
- AZ Checkpoint Export
- AZ Diagnose Policy Stats
- MCTS Benchmarks
- tk-engine TKP Arena Tests
- PlayStrategy Bot Runtime
- Tablebase Generator CLI
- Core Notation Round-Trip
- TKP Protocol Messages
- Tablebase Tuzdik Key Decode
- AZ Champion & Seed Bug
- AZ Self-play Fixture Contract
- PlayStrategy Bot Matchmaker
- MCTS Searcher
- Core Perft
- PlayStrategy Notation Parsing
- tk-play External Result Parsing
- tk-engine Binary Entry
- Gumbel Round Waste Bench
- Search Cancellation Primitives
- PlayStrategy Account API
- Self-play CLI Defaults
- MCTS Leaf Evaluator
- Tablebase Stats CLI
- AB Classic Agent
- Agent Net Evaluation
- tk-play Move Handling
- ADRs: Workspace, Ruleset, Move, Perft, Notation
- Core Ruleset Definitions
- Net Eval Loading
- SPSA Tuning
- tk-play Discovery Options
- ADRs: Position, Zobrist, Endgame, Search, TKP
- Book File Format
- Evaluation Queue Plan
- PlayStrategy Client Tests
- tk-play Board Animation JS
- Agent Spec Build
- Search Integration Tests
- Net Tensor Shape Checks
- Texel Tuning
- tk-play Clock State
- Search Eval Benchmarks
- NNUE Input Encoding
- Eval Weight Configs
- Greedy Agents
- MCTS Node
- Tablebase Consistency Tests
- Phase 4-6 Plans: NNUE & Neural Agents
- Notation Integration Tests
- Perf History & ADR Refs
- Process Agent Handshake Tests
- Book Entry Lookup
- Tablebase Fixed-Point Solver
- Weights IO Tests
- tk-play Session Metadata
- tkformats Self-play Tests
- Search Core Loop
- NNUE Search Benchmark
- Workspace Crate Dependencies
- Tablebase Brute-Force Solve
- Bridge Fixture Generation
- Move Generation Benchmarks
- Bridge Env Mapping Tests
- Core Board Display
- Evaluation Design Concepts
- Ruleset Variant Concepts
- Texel Recovery Tests
- Perft Depth Tests
- tk-play Manual Report
- Search Component Benchmarks
- Tablebase Layer Consistency
- PlayStrategy TKN Export Tests
- Tablebase Symmetry & Time Plan
- Docs Conventions & Batch Inference
- Core New Game Defaults
- TKP Protocol Formatting
- Adaptive Clock & TKP Anomaly
- Rules Invariant Fuzzing
- tk-play Game Analysis
- tk-play Frontend Options JS
- MCTS Options
- NNUE Encode Benchmark
- Tablebase Cross-Check Tests
- Agent Book Picking
- MCTS Agent Wrapper
- Book Move Choice
- NNUE Quantization Constants
- NNUE Weight Loading Checks
- Measurement Protocol & Batching
- Repo Layout & Changelog
- tk-play Book View
- Bridge Rules Validation Tests
- Book Load & Save
- Tablebase Mirror Probe
- PlayStrategy Move Translation Tests
- tk-play JSON Escaping
- tk-play Analysis Tests
- Tablebase Search Frontier
- Phase 2 & Project Map
- Phase 4-5 & Contributing Docs
- Agent Contract & Arena Design
- Random Agent
- NNUE Format & Dataset
- Bridge Kazakh Rules Port
- PlayStrategy Bot ADR & Agents
- tk-play Capture Gains
- tk-play Manual Report Types
- Core CRC32 Checksum
- Tuning Synthetic Data
- TKP Protocol & External Engines
- Process Agent & PlayStrategy Bridge
- Retrograde Tablebase Theory
- Gumbel AlphaZero Design
- External Engine Batching Practice
- Self-play CLI Options
- NNUE Dataset Labeling CLI
- Minimax Solver Tests
- Agent RNG
- NNUE Forward Pass
- tk-tools Book Build
- Opening Book Design
- External Anchor Findings
- AZ Campaign Plotting
- Bot Stop Event Test Helper
- tk-tools Test Fixtures
- Dummy ONNX Fixture Generator
- AB Agents & NNUE Encoding
- Gumbel Search Constants
- tk-arena-cli Tests
- Phase 0 & CI Workflow
- NNUE Metadata Checks
- NNUE Fixture Notes
- MCTS PUCT Child Selection
- AZ Campaign Chart Findings
- tk-agents Crate Root
- tk-play Board Rendering
- tk-tools Mismatch Debug
- MCTS Node Arena Tests
- AZ External Games & Analysis
- Phase 7 Measurement Cycle
- NNUE Correspondence Tests
- Book Byte Encoding
- Core MoveList Iterator
- MCTS Children Iterator
- Search NNUE Loading
- AZ Elo Chart (Light Theme)
- Roadmap 1.7 Round Sizing
- Experiment Records Index
- External App & Rules Questions
- Core Zobrist Key
- AZ Campaign Shell Script
- tkformats Package Init
- Eval ADR & Tuning Subproject
- AlphaZero Bridge Package
- AZ Training Package
- Benches Package
- NNUE Training Package
- PlayStrategy Bot Package
- Plots Package
- Integration Tests Package
- Tuning Package
- tkformats Package

## God Nodes (most connected - your core abstractions)
1. `Ruleset` - 271 edges
2. `Move` - 84 edges
3. `Budget` - 51 edges
4. `$` - 48 edges
5. `Session` - 43 edges
6. `TuzdikKey` - 42 edges
7. `Searcher` - 41 edges
8. `gumbel_opts()` - 40 edges
9. `Score` - 39 edges
10. `read_tksp()` - 38 edges

## Surprising Connections (you probably didn't know these)
- `Terminal regime explains the 32% nodes/s discrepancy` --semantically_similar_to--> `Measurement rules (ADR 0019 addenda)`  [INFERRED] [semantically similar]
  benches/RESULTS.md → CLAUDE.md
- `NNUE correspondence fixtures notes` --semantically_similar_to--> `ADR 0007 — Shambayev's perft as executable specification`  [INFERRED] [semantically similar]
  crates/tk-nnue/tests/fixtures/NOTES.md → docs/adr/0007-verificacion-por-perft.md
- `a_valid_layer_for_a_different_s_is_rejected()` --calls--> `write_layer()`  [INFERRED]
  bins/tk-tbgen/src/main.rs → crates/tk-tablebase/src/format.rs
- `a_corrupted_layer_is_rejected()` --calls--> `write_layer()`  [INFERRED]
  bins/tk-tbgen/src/main.rs → crates/tk-tablebase/src/format.rs
- `a_tuzdik_layer_with_a_mismatched_kazan_blanco_is_rejected()` --calls--> `write_tuzdik_layer()`  [INFERRED]
  bins/tk-tbgen/src/main.rs → crates/tk-tablebase/src/format.rs

## Import Cycles
- 2-file cycle: `crates/tk-search/src/mcts/gumbel.rs -> crates/tk-search/src/mcts/session.rs -> crates/tk-search/src/mcts/gumbel.rs`

## Hyperedges (group relationships)
- **Measurement protocol shared by coordinator, experiment-runner, perf-optimizer and training-runner** — adr_0019_measurement_protocol, claude_agents_experiment_runner, claude_agents_perf_optimizer, claude_agents_training_runner, claude_md_measurement_rules [INFERRED 0.85]
- **Roadmap item closing workflow: skill, docs-writer, reviewer, roadmap and ELO ledger** — claude_skills_close_roadmap_item_skill, claude_agents_docs_writer, claude_agents_reviewer, docs_roadmap_md, experiments_elo_md [EXTRACTED 1.00]
- **NNUE performance investigation across ADR 0015, i32 accumulator change and target-cpu proposal** — adr_0015_nnue, benches_results_md_nnue_incremental_vs_full_recompute, benches_results_md_nnue_i32_accumulator_optimization, benches_results_md_target_cpu_native_proposal, tk_nnue_crate [INFERRED 0.85]
- **Three competing tuzdik-per-pit weighting hypotheses tested by SPRT in Paso 9 (Arena traffic, masters hierarchy, uniform null)** — data_eval_eval_tuzdik_arena, data_eval_eval_tuzdik_masters, data_eval_eval_tuzdik_uniform, docs_adr_0010_arena_emparejamiento_y_estadistica [INFERRED 0.85]
- **Paso 9b evaluation weight tuning round: baseline, SPSA candidate and Texel candidate compared against the pre-Paso-9b default** — data_eval_eval_default, data_eval_eval_spsa_paso9b, data_eval_eval_texel_paso9b, data_eval_eval_pre_paso9b [INFERRED 0.80]
- **Frozen NNUE correspondence-regression mechanism: Bestemshi checkpoint, dump script and ADR 0015 format specification jointly define the fixtures** — crates_tk_nnue_tests_fixtures_notes, data_nets_bestemshi_nnue_v1, python_nnue_dump_reference_fixture, docs_adr_0015_nnue [EXTRACTED 1.00]
- **Gumbel AlphaZero Training Pipeline (ADR 0016)** — docs_adr_0016_mcts_gumbel_alphazero_adr0016, docs_architecture_tk_net, docs_architecture_python_az, docs_architecture_bins_tk_selfplay, docs_architecture_tk_formats [EXTRACTED 1.00]
- **ADR 0019 Measurement Protocol Ecosystem** — docs_adr_0019_protocolo_de_medicion_y_seleccion_de_modelo_adr0019, docs_adr_0019_protocolo_de_medicion_y_seleccion_de_modelo_two_stage_sprt_protocol, docs_adr_0019_protocolo_de_medicion_y_seleccion_de_modelo_gated_champion_selection, docs_architecture_tk_arena_cli [EXTRACTED 1.00]
- **Retrograde Tablebase Design and Verification (ADR 0014)** — docs_adr_0014_tablas_de_finales_por_analisis_retrogrado_adr0014, docs_adr_0014_tablas_de_finales_por_analisis_retrogrado_fixpoint_engine, docs_adr_0014_tablas_de_finales_por_analisis_retrogrado_canonical_index, docs_adr_0014_tablas_de_finales_por_analisis_retrogrado_tuzdikkey, docs_history_fase_3_fase3 [EXTRACTED 1.00]
- **AlphaZero champion network lineage across phases** — docs_history_fase_5_az_gen7, docs_history_fase_7_az_p7_gen6, experiments_az_training_az_gen7, experiments_az_training_az_p7_gen6, experiments_elo_az_p7_gen6 [EXTRACTED 1.00]
- **Tuzdik rule specification spanning rules docs and open questions** — docs_rules_kazakh_tuzdik, docs_rules_open_questions_q1, docs_rules_open_questions_q2, docs_rules_open_questions_q7, docs_rules_open_questions_q8, docs_tablebase_format_turn_symmetry [EXTRACTED 1.00]
- **Engine-speed diagnosis driving roadmap in-process inference items** — docs_reviews_2026_09_20_engine_review_inference_gap, docs_roadmap_1_2, docs_roadmap_2_1, docs_roadmap_2_2, docs_plans_search_speed_batched_inference [EXTRACTED 1.00]
- **P7-SPRT Two-Stage Measurement Pipeline (Phase 7 Blocks A/B/D/E)** — experiments_log_2026_09_18_phase7_blockA_validating_instrument, experiments_log_2026_09_18_phase7_blockB_offline_diagnosis_retraining, experiments_log_2026_09_18_phase7_blockD_generational_loop_gate, experiments_log_2026_09_18_phase7_blockE_three_publishable_measurements [INFERRED 0.85]
- **Opening Book Validation Saga (Build, Fix, Closing Measurement)** — experiments_log_2026_09_17_phase6_step4_opening_book, experiments_log_2026_09_17_phase6_step4_rerun_opening_book, experiments_log_2026_09_18_phase6_closing_final_strength_portrait [INFERRED 0.85]
- **Adaptive vs Trivial Clock Manager Comparison Saga** — experiments_log_2026_09_17_phase6_step2_adaptive_vs_trivial_time_manager, experiments_log_2026_09_17_phase6_step2_rerun_adaptive_vs_trivial, experiments_log_2026_09_19_roadmap_1_6_step0_adaptive_clock_long_control [INFERRED 0.85]
- **Roadmap 1.2 Equal-Time Measurement Campaign** — experiments_log_2026_09_20_roadmap_1_2_closing_batched_inference_batched_inference, experiments_log_2026_09_20_roadmap_1_2_followup_single_ort_thread_intra_op_1, experiments_log_2026_09_20_roadmap_1_2_closing_batched_inference_tk_arena_cli [INFERRED 0.85]
- **Value-Head Result-Weighting Lesson (az & nnue)** — python_az_usage_w_result_w_margin_experiment, python_nnue_usage_w_result_experiment, python_az_train_az, python_nnue_train_nnue [INFERRED 0.80]
- **Shared Kazakh Rules Translation Layer** — python_alphazero_bridge_kazakh_rules, python_playstrategy_bot_tkrules, python_alphazero_bridge_tkp_bridge [EXTRACTED 1.00]

## Communities (214 total, 21 thin omitted)

### Community 0 - "Eval Dataset Building"
Cohesion: 0.05
Nodes (71): bool_to_f64(), build_dataset_rows(), csv_escape(), dataset_csv_has_matching_margin_and_static_eval(), dataset_rows_for_game(), dataset_rows_for_game_discards_a_pv_that_reaches_a_terminal_leaf(), dataset_winner(), DatasetRow (+63 more)

### Community 1 - "AlphaZero Agent & Book"
Cohesion: 0.06
Nodes (58): Add, AddAssign, crate, a_covered_position_is_played_from_the_book_without_searching(), an_illegal_book_move_falls_back_to_search_instead_of_being_played(), AzAgent, choose_on_the_initial_position_plays_legally(), choose_resumable_matches_choose_with_insight() (+50 more)

### Community 2 - "tk-play HTTP Server"
Cohesion: 0.05
Nodes (58): MAX_BODY_BYTES, MAX_HEADER_LINE_BYTES, MAX_HEADERS, parse_form(), parse_form_decodes_percent_and_plus(), percent_decode(), read_request(), read_request_captures_the_origin_header() (+50 more)

### Community 3 - "ADRs: Arena, TKP, Tablebase, NNUE, Gumbel"
Cohesion: 0.06
Nodes (71): ADR 0010 (SPRT min-pairs / evaluation queue), ADR 0013 (modern standby / process failure diagnosis), ADR 0014 (tablebase probe), ADR 0015 (NNUE), ADR 0016 (Gumbel search constants), ADR 0017 (clock managers), ADR 0018 (opening book), ADR 0019 (measurement protocol / P7-SPRT / generational gate) (+63 more)

### Community 4 - "AZ Training Dataset Tests"
Cohesion: 0.07
Nodes (64): _concat_datas(), _nearest_game_boundary_split(), Dataset, NamedTuple, ndarray, Path, slice, Raises `TkspError` if two of `datas` (already read from the corresponding… (+56 more)

### Community 5 - "NNUE Training Dataset"
Cohesion: 0.06
Nodes (55): argparse, numpy, Training-side logic over the self-play `.tksp` dataset (ADR 0016 D5, addendum…, Dataset, NamedTuple, Training-side wrapper over the NNUE dataset `.tkds` (ADR 0015 D1). The format…, Wraps a `TkdsData` as a `torch.utils.data.Dataset` for `DataLoader`. Each…, Splits `data` into training/validation by contiguous index block. Deliberately… (+47 more)

### Community 6 - "Core Game & TKN Parsing"
Cohesion: 0.08
Nodes (39): classify(), from_tkn_all_reads_a_single_game_as_a_vec_of_one(), from_tkn_all_reads_two_concatenated_games(), from_tkn_rejects_an_illegal_move(), from_tkn_tolerates_semicolon_and_brace_comments(), Game, IllegalMoveError, parse_header_line() (+31 more)

### Community 7 - "tk-play Serve Tests"
Cohesion: 0.11
Nodes (56): a_game_with_a_book_is_accepted_with_and_without_varied_openings(), a_move_for_a_position_that_has_moved_on_is_rejected_as_a_conflict(), a_post_from_a_foreign_origin_is_rejected(), a_post_from_the_servers_own_origin_is_accepted(), a_timed_out_game_is_offered_and_resumes_playable(), an_engine_move_request_for_a_position_that_has_moved_on_is_rejected_as_a_conflict(), an_illegal_move_is_rejected_without_breaking_the_game(), an_illegal_rival_move_is_rejected_without_breaking_the_external_session() (+48 more)

### Community 8 - "Champion Agent & Assets"
Cohesion: 0.05
Nodes (42): collections_abc, dataclasses, az-p7-gen6.onnx Network, clock_budget_trivial Time Manager, Game gwb76iHJ vs mbappe29, Opening Book kazakh-az-gen7-book-fixed.tkb, Priapo (PlayStrategy BOT Account), docs/plans/time-management.md (+34 more)

### Community 9 - "Self-play Dataset Format"
Cohesion: 0.09
Nodes (51): a_bad_magic_is_rejected(), a_flipped_byte_in_the_body_is_detected(), a_policy_len_mismatch_is_rejected(), a_record_count_out_of_range_is_rejected(), a_truncated_body_is_rejected(), an_input_len_mismatch_is_rejected(), an_unknown_ruleset_byte_is_rejected(), an_unsupported_version_is_rejected() (+43 more)

### Community 10 - "Gumbel MCTS Session Tests"
Cohesion: 0.07
Nodes (46): gumbel_policy_snapshot(), continue_gumbel_session_discards_a_clock_cut_first_round_from_policy_target_and_visits(), continue_gumbel_session_first_round_uses_the_carried_rate_instead_of_wasting_the_whole_budget(), continue_gumbel_session_on_a_forced_move_is_a_cheap_no_op(), continue_gumbel_session_spends_real_additional_work_on_the_same_tree(), early_stop_is_off_by_default_and_none_matches_the_pre_bloque_4_behaviour(), early_stop_spends_far_fewer_nodes_than_an_equivalent_search_without_it(), early_stop_with_an_unreachable_target_never_fires() (+38 more)

### Community 11 - "Arena Tournament & Agents"
Cohesion: 0.10
Nodes (45): small_tournament(), accumulate_agent_totals(), accumulate_forfeits(), agent_totals_follow_the_agent_across_the_pairs_colour_swap(), AgentTotals, an_unknown_agent_aborts_the_match_with_build_error(), ArenaError, base_config() (+37 more)

### Community 12 - "Tablebase Canonical Index"
Cohesion: 0.09
Nodes (46): a_self_mirroring_board_is_still_not_a_fixed_point_because_turn_always_flips(), binomial(), binomial_table(), brute_force_free_pits(), brute_force_mirror_hoyos(), brute_force_valid_keys(), composition_count(), composition_decode() (+38 more)

### Community 13 - "PlayStrategy Bot Tests"
Cohesion: 0.08
Nodes (34): challenge(), FakeClient, FakeEngine, FlakyStream, game_full(), make_bot(), make_game(), no_sleep() (+26 more)

### Community 14 - "Core Rules & Sowing"
Cohesion: 0.09
Nodes (42): Position, Undo, a_full_lap_refills_the_source_and_feeds_a_tuzdik(), a_landing_pit_can_gain_two_stones_in_one_sowing_and_still_tuzdik(), a_single_stone_goes_to_the_next_pit(), a_sowing_of_more_than_one_lap_still_feeds_two_live_tuzdiks(), a_symmetric_tuzdik_is_forbidden(), a_tuzdik_can_keep_its_stones_when_q2_is_answered_the_other_way() (+34 more)

### Community 15 - "tk-play Frontend Board JS"
Cohesion: 0.09
Nodes (49): boardFromState(), showBook(), wireBookExplorer(), wireSetupForm(), applyNewGame(), applyServerState(), beginMove(), checkLowTime() (+41 more)

### Community 16 - "tk-play View Layer JS"
Cohesion: 0.17
Nodes (40): emit(), $, el(), replaceChildren(), setClass(), setDisplay(), setText(), legalMovesFor() (+32 more)

### Community 17 - "Agent Spec & AB Variants"
Cohesion: 0.11
Nodes (47): ab_accepts_an_existing_nnue_network(), ab_accepts_an_existing_tablebase_directory(), ab_classic_also_accepts_nnue_and_reports_ab_nnue(), ab_classic_is_an_alias_for_ab(), ab_nnue_with_param_also_builds_and_reports_ab_nnue(), ab_nnue_without_param_falls_back_to_the_classic_evaluator(), ab_rejects_a_missing_tablebase_directory(), ab_rejects_a_missing_weights_file() (+39 more)

### Community 18 - "AZ Train Stats Tests"
Cohesion: 0.08
Nodes (45): _pack_record(), Path, Comprueba el registro estructurado `<out>.train.json` de `train_az.py`.…, `--dataset` con varias rutas entrena sobre la concatenación de todas (ventana…, Guarda contra reintroducir la doble lectura de `.tksp` que `train()` evita a…, test_train_accepts_a_replay_window_of_several_datasets(), test_train_lr_schedule_constant_keeps_lr_fixed(), test_train_lr_schedule_cosine_decreases_lr_and_records_it() (+37 more)

### Community 19 - "tk-play API JSON"
Cohesion: 0.11
Nodes (42): board_snapshot_json(), engine_move_json(), error_json(), external_json(), external_session_requires_rival_and_platform(), form(), get(), legal_move_json() (+34 more)

### Community 20 - "Self-play Binary"
Cohesion: 0.11
Nodes (47): a_full_game_terminates_and_stats_match_records(), a_full_rollout_game_terminates_and_stats_match_records(), a_game_ending_inside_the_opening_leaves_a_game_id_gap_without_breaking_anything(), assert_margin_matches_outcome(), assert_policy_well_formed(), default_game_opts(), determinism_holds_with_opening_and_temperature_active(), different_base_seeds_produce_independent_games_not_a_reshuffle() (+39 more)

### Community 21 - "TKP Protocol Server"
Cohesion: 0.08
Nodes (34): Clone, basic_session_produces_a_legal_move(), BESTMOVE_STALL, drain_worker(), Engine, eof_right_after_go_waits_for_bestmove(), FirstMoveEngine, quit_right_after_go_waits_for_bestmove() (+26 more)

### Community 22 - "tk-tools CLI"
Cohesion: 0.08
Nodes (45): AnalyseArgs, Cli, Command, EngineArgs, HumanColor, install_panic_hook(), main(), PlayArgs (+37 more)

### Community 23 - "tk-play Frontend API JS"
Cohesion: 0.10
Nodes (43): endSession(), skipAnimation(), api, call(), handleApiError(), pollUntilDone(), resync(), boardFromMid() (+35 more)

### Community 24 - "AlphaZero TKP Bridge"
Cohesion: 0.07
Nodes (27): Bridge, spin(), empty_snapshot(), History, load_position_into_env(), load_third_party(), main(), _make_kazakh_env_class() (+19 more)

### Community 25 - "Arena Test Agents"
Cohesion: 0.06
Nodes (17): IllegalAgent, PanicAgent, Position, Sleepy100Agent, SleepyAgent, SleepyPanicAgent, AlwaysIllegalAgent, NodeCostAgent (+9 more)

### Community 26 - "Arena Reporting"
Cohesion: 0.10
Nodes (31): agent_totals_json(), all_wins_pentanomial_is_reported_as_infinite_elo(), config_json(), elo_fields(), forfeits_json(), Json, json_string(), match_json() (+23 more)

### Community 27 - "Tablebase File Format"
Cohesion: 0.11
Nodes (39): a_flipped_byte_in_the_body_is_detected(), a_header_declaring_an_overflowing_entry_count_is_rejected(), a_tuzdik_layer_is_not_silently_readable_as_a_plain_one_or_vice_versa(), a_tuzdik_layer_mismatched_kazan_blanco_is_detectable_without_trusting_the_path(), a_tuzdik_layer_with_an_unknown_version_is_rejected(), an_unknown_ruleset_tag_is_rejected(), an_unsupported_version_is_rejected(), entry_count_mismatch_is_rejected_on_write() (+31 more)

### Community 28 - "tk-play Asset Discovery"
Cohesion: 0.11
Nodes (40): discovery_json(), external_hint_json(), a_root_only_probe_book_is_not_offered(), a_same_shape_rebuild_supersedes_the_older_one(), an_unparseable_tkb_file_is_not_offered(), an_unparseable_tkn_file_is_not_offered_as_resumable(), book_path(), BookCandidate (+32 more)

### Community 29 - "Arena Elo Statistics"
Cohesion: 0.10
Nodes (26): add_pair_fills_correct_bins_and_tallies(), central_cube_gives_zero_elo_with_symmetric_ci(), confidence_interval_narrows_with_more_pairs(), elo_estimate(), elo_from_score(), elo_from_score_roundtrip_and_extremes(), EloEstimate, fmt_signed() (+18 more)

### Community 30 - "Core Color & Move Parsing"
Cohesion: 0.10
Nodes (9): color_label_es(), color_str(), Color, Position, Formatter, Option, Result, Position (+1 more)

### Community 31 - "NNUE Dataset Format"
Cohesion: 0.09
Nodes (36): a_different_input_len_is_rejected(), a_flipped_byte_in_the_body_is_detected(), an_unknown_ruleset_tag_is_rejected(), an_unsupported_version_is_rejected(), DatasetError, FORMAT_VERSION, Header, HEADER_LEN (+28 more)

### Community 32 - "TKP Engine Process Spawn"
Cohesion: 0.09
Nodes (25): Option, Result, String, spawn(), ChildStdin, DEFAULT_HANDSHAKE_TIMEOUT, go_wait(), NO_TIMEOUT (+17 more)

### Community 33 - "Clock Budget"
Cohesion: 0.08
Nodes (27): advanced_game_gets_a_bigger_share_than_the_opening_of_the_same_clock(), clock_budget(), clock_budget_ms(), clock_budget_never_dips_below_the_margin(), clock_budget_never_spends_more_than_a_fair_share_of_one_move(), clock_budget_trivial(), clock_budget_trivial_ms(), estimate_moves_left() (+19 more)

### Community 34 - "Gumbel Search Report"
Cohesion: 0.12
Nodes (29): completed_q(), finish_gumbel_report(), GumbelProgress, GumbelReport, GumbelSnapshot, halve_candidates(), MctsSearcher<E>, RoundOutcome (+21 more)

### Community 35 - "Core Move Notation"
Cohesion: 0.09
Nodes (15): opening_notation(), String, list_push_and_read(), Move, .DECLINE_TUZDIK, .NONE, .SOURCE_MASK, MoveList (+7 more)

### Community 36 - "tk-play Session Engine Handle"
Cohesion: 0.09
Nodes (27): BoardSnapshot, EngineHandle, EngineMoveInfo, LegalMoveInfo, lock_slot(), Arc, AtomicBool, Box (+19 more)

### Community 37 - "tk-arena-cli Binary"
Cohesion: 0.08
Nodes (24): build_tournament(), Cli, Command, CommonArgs, effective_threads(), install_panic_hook(), main(), parse_specs() (+16 more)

### Community 38 - "Arena Referee"
Cohesion: 0.11
Nodes (30): a_crash_takes_precedence_over_a_timeout(), a_timed_out_moves_nodes_still_count_on_its_own_colours_side(), depth_time_control_never_times_out_a_slow_agent(), Forfeit, GameRecord, GameSetup, illegal_move_forfeits_the_game(), NodeCostAgent (+22 more)

### Community 39 - "tk-play Asset Serving"
Cohesion: 0.17
Nodes (35): api, Request, Vec, ASSETS, CSS, dispatch(), dispatch_hint(), dispatch_move() (+27 more)

### Community 40 - "Bridge Opponent Position"
Cohesion: 0.11
Nodes (15): opponent(), Position, The two rows as ``[white_row, black_row]`` (copies)., Absolute pit of ``owner``'s tuzdik, if any., Every legal move (0-based source pits of the side to move). The tuzdik is…, Where the last stone of the sowing from ``src_abs`` lands, and how many stones…, Whether a last stone landing on ``last_abs`` and leaving ``stones`` there…, Plays ``move`` in place (``rules.rs::make_move``) and returns ``self``. Raises… (+7 more)

### Community 41 - "tkformats Dataset Tests"
Cohesion: 0.12
Nodes (30): dataset, ndarray, slice, fixture, Path, small_tkds(), test_read_tkds_has_expected_shape(), test_train_val_split_does_not_mix_the_cut() (+22 more)

### Community 42 - "PlayStrategy Bot Engine Restart"
Cohesion: 0.10
Nodes (15): FailingEngine, ``new_game`` succeeds; every ``bestmove`` raises. For engine-restart tests., make_engine(), ``TkpEngine`` against a fake TKP subprocess (``fake_tkp.py``), no real engine…, test_die_marks_the_engine_dead(), test_handshake_exposes_the_engine_options_and_normal_bestmove(), test_hang_times_out_and_uses_the_white_clock_not_the_larger_one(), EngineError (+7 more)

### Community 43 - "ORT Thread Scaling Bench"
Cohesion: 0.12
Nodes (32): Args, az_default_gumbel_options(), build_position(), champion_net_path(), Config, Fingerprint, GUMBEL_SEED, main() (+24 more)

### Community 44 - "Search Transposition Table"
Cohesion: 0.11
Nodes (18): a_proven_entry_survives_a_later_unproven_store_of_the_same_key(), Bound, Bucket, BUCKET_WAYS, clear_forgets_everything(), Entry, .EMPTY, .PROVEN (+10 more)

### Community 45 - "AZ Checkpoint Export"
Cohesion: 0.10
Nodes (26): export, model, onnx, export_checkpoint(), export_state_dict(), load_checkpoint(), main(), Path (+18 more)

### Community 46 - "AZ Diagnose Policy Stats"
Cohesion: 0.12
Nodes (31): build_report(), main(), policy_stats(), print_report(), ndarray, Path, Cheap offline diagnostics for a self-play `.tksp` dataset (Fase 7, Bloque B).…, Read the dataset and compute every statistic this tool reports. (+23 more)

### Community 47 - "MCTS Benchmarks"
Cohesion: 0.12
Nodes (22): az_default_gumbel_options(), bench_clock_overshoot(), bench_gumbel_time_budget(), bench_instant_now(), champion_net_path(), GUMBEL_BUDGETS_MS, GUMBEL_SAMPLES, GUMBEL_SEED (+14 more)

### Community 48 - "tk-engine TKP Arena Tests"
Cohesion: 0.10
Nodes (26): a_tkp_agent_losing_its_binary_mid_match_forfeits_but_the_match_continues(), a_tkp_agent_that_never_spawns_fails_the_match_before_any_pair_is_played(), build_agent_reports_a_missing_tkp_binary_as_external_error(), champion_net_path(), copy_engine_binary(), engine_cmd(), PathBuf, String (+18 more)

### Community 49 - "PlayStrategy Bot Runtime"
Cohesion: 0.10
Nodes (14): Bot, build_config(), Config, decide_challenge(), engine_factory(), Game, our_color(), player_name() (+6 more)

### Community 50 - "Tablebase Generator CLI"
Cohesion: 0.11
Nodes (25): a_corrupted_layer_is_rejected(), a_tuzdik_layer_with_a_mismatched_kazan_blanco_is_rejected(), a_tuzdik_layer_with_a_mismatched_tuzdik_key_is_rejected(), a_valid_layer_for_a_different_s_is_rejected(), Cli, existing_layer_is_valid(), existing_tuzdik_layer_is_valid(), layer_path() (+17 more)

### Community 51 - "Core Notation Round-Trip"
Cohesion: 0.11
Nodes (15): color, notation_round_trips_over_a_whole_game(), NotationError, parse_row(), parse_tuzdik_field(), ParseMoveError, Position, Display (+7 more)

### Community 52 - "TKP Protocol Messages"
Cohesion: 0.11
Nodes (22): clock_budget_trivial(), clock_budget_trivial_agrees_with_tk_clock(), Command, commands_round_trip(), GoParams, info_policy_round_trips(), OptionDesc, OptionKind (+14 more)

### Community 53 - "Tablebase Tuzdik Key Decode"
Cohesion: 0.29
Nodes (28): decode_with_tuzdik_key(), tuzdik_key_index(), tuzdik_key_index_functions_reduce_to_the_plain_ones_without_tuzdik(), TuzdikKey, layer_file_path_with_tuzdik_key(), a_black_to_move_symmetric_query_with_a_missing_mirror_file_is_not_covered(), a_black_to_move_symmetric_query_with_a_version_mismatched_mirror_file_is_not_covered(), a_file_at_the_wrong_s_is_rejected_instead_of_trusted() (+20 more)

### Community 54 - "AZ Champion & Seed Bug"
Cohesion: 0.07
Nodes (30): az / gumbel-az agent, az-gen7 champion network, Repetition window WINDOW=2, tk-selfplay --seed independence bug, tk-net crate (ONNX inference), bins/tk-selfplay, mcts / uct agent, mcts clock overrun root cause (node Drop cost) (+22 more)

### Community 55 - "AZ Self-play Fixture Contract"
Cohesion: 0.08
Nodes (26): dtype, pathlib, pytest, Ancla de contrato entre el escritor real (`bins/tk-selfplay`, Rust) y el lector…, test_el_fixture_v2_se_lee_y_trae_los_campos_nuevos(), test_fixture_last_record_matches_known_values(), test_fixture_record_0_matches_known_values(), test_fixture_record_1_matches_known_values() (+18 more)

### Community 56 - "PlayStrategy Bot Matchmaker"
Cohesion: 0.10
Nodes (15): main(), parse_clock(), ``"5+2"`` (minutes+seconds) or ``"300+2"`` (seconds when >= 60)., token_from_env(), Matchmaker, MatchmakingConfig, Pending, Event (+7 more)

### Community 57 - "MCTS Searcher"
Cohesion: 0.18
Nodes (19): E, timed_overshoot(), run_batch_matches_evaluating_one_descent_at_a_time(), MctsOptions, Selection, descend_with(), Descent, DescentLeaf (+11 more)

### Community 58 - "Core Perft"
Cohesion: 0.12
Nodes (21): parallel_perft(), parallel_perft_stats(), ply2_nodes(), rate(), report_stats(), Duration, Position, String (+13 more)

### Community 59 - "PlayStrategy Notation Parsing"
Cohesion: 0.12
Nodes (27): NotationError, _parse_row(), _parse_tuzdik(), _parse_uint(), ValueError, A TK-FEN string or a move text is malformed or illegal., Parses TK-FEN with the validation of ``Position::from_tkfen``., abs_index() (+19 more)

### Community 60 - "tk-play External Result Parsing"
Cohesion: 0.20
Nodes (9): ExternalResult, PathBuf, Result, Self, String, sanitize_name(), Session, .THINK_MORE_MULTIPLIER (+1 more)

### Community 61 - "tk-engine Binary Entry"
Cohesion: 0.15
Nodes (21): BOOK_SEED, build_net_agent(), gumbel_progress_to_info(), iteration_to_info(), main(), policy_entries(), POLL_INTERVAL, report_to_info() (+13 more)

### Community 62 - "Gumbel Round Waste Bench"
Cohesion: 0.15
Nodes (23): Args, az_default_gumbel_options(), build_position(), champion_net_path(), GUMBEL_SEED, main(), measure(), median() (+15 more)

### Community 63 - "Search Cancellation Primitives"
Cohesion: 0.15
Nodes (9): Arc, AtomicBool, FnMut, Instant, Option, Position, Searcher, Stats (+1 more)

### Community 64 - "PlayStrategy Account API"
Cohesion: 0.13
Nodes (6): PlayStrategy, ``/api/stream/event``: ``challenge``, ``challengeCanceled``,…, ``/api/bot/game/stream/{id}``: ``gameFull`` first, then ``gameState`` (and…, ``POST /api/challenge/{username}``. The spec's ``variant`` enum only lists…, ``online``/``playing``/``title`` of up to 50 users per call., Usernames of the ``/player/top/{n}/{perf}`` page, best first. The JSON route of…

### Community 65 - "Self-play CLI Defaults"
Cohesion: 0.09
Nodes (19): assert_round_trip_matches(), DEFAULT_C_PUCT, DEFAULT_C_SCALE, DEFAULT_C_VISIT, DEFAULT_M, DEFAULT_NORMALISE_Q, DEFAULT_OPENING_PLIES, DEFAULT_SIMULATIONS (+11 more)

### Community 66 - "MCTS Leaf Evaluator"
Cohesion: 0.14
Nodes (13): TimedEvaluator<E>, LeafEval, LeafEvaluator, Position, Self, Vec, UniformRollout, Xorshift64 (+5 more)

### Community 67 - "Tablebase Stats CLI"
Cohesion: 0.13
Nodes (19): format_bytes(), GRAPH_BYTES_PER_ENTRY, grouped(), kazan_blanco_repartos(), layers_to_report(), peak_ram_bytes(), Reachability, reachable_layer_counts() (+11 more)

### Community 68 - "AB Classic Agent"
Cohesion: 0.17
Nodes (17): a_covered_position_is_played_from_the_book_without_searching(), AbAgent, an_uncovered_position_falls_back_to_search(), DEFAULT_DEPTH, depth_budget_is_honoured_and_move_is_legal(), depth_cap_overrides_a_larger_budget(), AsRef, Into (+9 more)

### Community 69 - "Agent Net Evaluation"
Cohesion: 0.18
Nodes (20): assert_priors_exactly_mask_and_renormalise(), end_to_end_search_after_a_few_moves_plays_legally(), end_to_end_search_from_the_initial_position_plays_legally(), evaluate_batch_returns_rows_in_input_order(), evaluate_itself_can_never_produce_a_non_positive_sum(), fixture_path(), NetworkEvaluator, NetworkEvaluator<'a> (+12 more)

### Community 70 - "tk-play Move Handling"
Cohesion: 0.19
Nodes (22): a_well_formed_legal_move_parses(), engine_turn(), finish(), human_turn(), HumanInput, io_err(), parse_human_input(), PlayConfig (+14 more)

### Community 71 - "ADRs: Workspace, Ruleset, Move, Perft, Notation"
Cohesion: 0.09
Nodes (25): tk-tools perft CLI subcommand, ADR 0001 — Rust workspace and Python for training, ADR 0002 — Ruleset as a runtime value, not a type parameter, ADR 0006 — 1-byte Move and heap-free MoveList, ADR 0007 — Shambayev's perft as executable specification, ADR 0008 — Concrete decisions for TK-FEN and TKN, ADR 0021 — Documentation and repository conventions, docs/history/project-brief.md (+17 more)

### Community 72 - "Core Ruleset Definitions"
Cohesion: 0.09
Nodes (11): MAX_PITS, MAX_PITS_PER_SIDE, RULESET_NAMES, build_tables(), MAX_COUNT, TUZDIK_STATES, ZOBRIST, ZOBRIST_SEED (+3 more)

### Community 73 - "Net Eval Loading"
Cohesion: 0.17
Nodes (17): assert_net_eval_close(), evaluate_batch_matches_evaluate_position_by_position(), load_rejects_garbage_bytes(), NetError, NetEval, PolicyValueNet, AsRef, Display (+9 more)

### Community 74 - "SPSA Tuning"
Cohesion: 0.11
Nodes (18): gain_schedules(), main(), _parse_args(), Namespace, ndarray, Path, SPSA (Simultaneous Perturbation Stochastic Approximation) skeleton for `tk-…, One SPSA update step from a head-to-head match's win rate for `theta + c_k *… (+10 more)

### Community 75 - "tk-play Discovery Options"
Cohesion: 0.17
Nodes (15): board_snapshot(), build_options(), build_options_accepts_a_discovered_net_and_book(), build_options_for_net_tb_requires_both_files(), build_options_rejects_a_file_not_in_the_discovered_list(), discovery_with_kazakh_net(), fresh_book_seed(), Drop (+7 more)

### Community 76 - "ADRs: Position, Zobrist, Endgame, Search, TKP"
Cohesion: 0.10
Nodes (24): commit a3e662f (killers removal), ADR 0003 — Compact Position (33 bytes) and Undo as full snapshot, ADR 0004 — Zobrist key design, ADR 0005 — End-of-game semantics, atsyrau, score, move limit, ADR 0011 — Classical search: PVS, TT, ordering, domain extension, ADR 0013 (TKP protocol, external stop flag), docs/history/fase-2.md (§Deviations), board_key() (pits+tuzdiks+turn, no kazans) (+16 more)

### Community 77 - "Book File Format"
Cohesion: 0.20
Nodes (21): a_flipped_byte_in_the_body_is_detected(), an_unknown_ruleset_tag_is_rejected(), an_unsupported_version_is_rejected(), Entry, ENTRY_LEN, FORMAT_VERSION, Header, HEADER_LEN (+13 more)

### Community 78 - "Evaluation Queue Plan"
Cohesion: 0.12
Nodes (24): docs/plans/evaluation-queue.md (shared evaluation queue plan), Determinism decision: --threads 1 stays bit-exact, KataGo NNEvaluator batching practice, Plan: search speed for az, Batched inference (roadmap 1.2), Threads for search_gumbel (roadmap 1.1 / 4.3), Plan: the next training campaign, Review: state of the engine and where the effort goes (2026-09-20) (+16 more)

### Community 79 - "PlayStrategy Client Tests"
Cohesion: 0.16
Nodes (14): ApiError, RuntimeError, A non-2xx answer, with the status code and the body PlayStrategy sent.…, client_with(), FakeResponse, FakeSession, ``PlayStrategy`` transport against a fake ``requests.Session`` (no network)., test_429_raises_api_error_with_default_retry_after() (+6 more)

### Community 80 - "tk-play Board Animation JS"
Cohesion: 0.25
Nodes (19): playLeg(), absIndex(), boardPitAt(), cloneBoard(), colorAndPit1FromAbs(), setBoardPitAt(), sowingPath(), sowingSteps() (+11 more)

### Community 81 - "Agent Spec Build"
Cohesion: 0.18
Nodes (20): AgentSpec, build_az(), BuildError, construct_az(), expect_build_az_err(), expect_build_err(), parse_bool(), parse_params() (+12 more)

### Community 82 - "Search Integration Tests"
Cohesion: 0.13
Nodes (16): Outcome, terminal_score(), depth_one_picks_the_biggest_immediate_capture(), kazan_gain(), kazan_only_weights(), mtdf_agrees_with_pvs_on_the_root_score(), pv_is_legal_and_ends_where_the_score_says(), random_position() (+8 more)

### Community 83 - "Net Tensor Shape Checks"
Cohesion: 0.14
Nodes (22): check_tensor_shape(), check_tensor_shape_accepts_a_matching_dynamic_batch_tensor(), check_tensor_shape_rejects_a_mismatched_fixed_dimension(), check_tensor_shape_rejects_a_non_tensor_value_type(), check_tensor_shape_rejects_a_static_batch_dimension(), check_tensor_shape_rejects_wrong_dtype(), check_tensor_shape_rejects_wrong_rank(), EVAL_TOLERANCE (+14 more)

### Community 84 - "Texel Tuning"
Cohesion: 0.17
Nodes (22): fit_k(), loss(), fit_weights(), load_dataset(), _log_loss(), _logistic_loss_and_grad(), main(), _parse_args() (+14 more)

### Community 85 - "tk-play Clock State"
Cohesion: 0.15
Nodes (11): clock_state_counts_down_and_credits_increment(), clock_state_reports_a_timeout_without_mutating(), ClockState, DEFAULT_GRACE, parse_u64(), Duration, FromStr, Result (+3 more)

### Community 86 - "Search Eval Benchmarks"
Cohesion: 0.12
Nodes (14): bench_evaluate(), Criterion, Position, Vec, sample(), SAMPLES, SEED, load_nnue_reports_a_loaded_network() (+6 more)

### Community 87 - "NNUE Input Encoding"
Cohesion: 0.13
Nodes (20): absolute_of_canonical(), bestemshi_has_no_tuzdik_and_marks_padding_pits_absent(), canonical_index_of_absolute(), CANONICAL_PITS, COUNT_BINS, encode(), expected_pit_features(), FEATURES_PER_PIT (+12 more)

### Community 88 - "Eval Weight Configs"
Cohesion: 0.10
Nodes (21): commit 384276f (Paso 9 eval / static-gain ordering removal), commit 66f81f7 (origin of Paso 9 default weights), Texel training corpus (data/corpus/texel-{a,b,c}.tkn), eval-default.yaml (Texel-tuned Paso 9b production weights), eval-no-mobility.yaml (mobility feature ablation), eval-no-parity.yaml (parity feature ablation), eval-pre-paso9.yaml (weights before Paso 9), eval-pre-paso9b.yaml (weights before Paso 9b) (+13 more)

### Community 89 - "Greedy Agents"
Cohesion: 0.19
Nodes (11): argmax_with_random_tiebreak(), greedy_capture_avoids_the_non_capturing_opening_pit(), greedy_capture_plays_a_full_legal_game_against_random(), greedy_eval_prefers_the_winning_move(), greedy_eval_same_seed_is_reproducible(), GreedyCapture, GreedyEval, FnMut (+3 more)

### Community 90 - "MCTS Node"
Cohesion: 0.13
Nodes (16): ASSUMED_SIMS_PER_SEC, CHECK_EVERY, Children, Node, NODE_CAPACITY_CAP, outcome_value(), q_from_parent(), Duration (+8 more)

### Community 91 - "Tablebase Consistency Tests"
Cohesion: 0.16
Nodes (19): build_position(), check_one(), Checked, kazakh_layers_are_consistent_with_tk_core_successors(), kazan_picks(), MAX_S, Mismatch, probed_value() (+11 more)

### Community 92 - "Phase 4-6 Plans: NNUE & Neural Agents"
Cohesion: 0.11
Nodes (21): Phase 4 Plan — NNUE, ADR 0015 — NNUE, Overfitting to endgames risk (Oware warning), Phase 5 Plan — Neural agents via self-play, ADR 0016 — MCTS Gumbel AlphaZero, Phase 6 Plan — Competitive consolidation, ADR 0017 — Competitive engine, ADR 0018 — Opening book (+13 more)

### Community 93 - "Notation Integration Tests"
Cohesion: 0.12
Nodes (8): random_game(), random_positions(), Game, Position, Vec, tkfen_round_trips_over_a_thousand_random_positions_per_ruleset(), tkn_round_trips_a_game_starting_from_a_non_initial_tkfen(), tkn_round_trips_over_two_hundred_random_games_per_ruleset()

### Community 94 - "Perf History & ADR Refs"
Cohesion: 0.12
Nodes (20): ADR 0004 (incremental Zobrist key), ADR 0011 (PVS/TT/move ordering), ADR 0015 (NNUE), ADR 0016 (search_gumbel time-budget rounding), benches/RESULTS.md performance log, Arena benchmark (Phase 1), Candidate optimizations C1-C5 (not applied), Discarded final round in search_gumbel wastes 28.2% of budget on average (item 1.7) (+12 more)

### Community 95 - "Process Agent Handshake Tests"
Cohesion: 0.11
Nodes (6): run(), PathBuf, run_check(), perft, OPENING_NOTATION, tk_core

### Community 96 - "Book Entry Lookup"
Cohesion: 0.19
Nodes (12): Book, entries_built_out_of_order_still_binary_search_correctly(), moves_finds_a_present_position_best_weight_first(), moves_returns_empty_for_an_absent_position(), Entry, PathBuf, RulesetTag, Vec (+4 more)

### Community 97 - "Tablebase Fixed-Point Solver"
Cohesion: 0.28
Nodes (15): acyclic_three_node_chain_matches_hand_negamax(), Graph, lone_self_loop_with_no_other_option_resolves_to_zero(), MAX_JACOBI_PASSES, Node, resolve_value(), FnMut, Self (+7 more)

### Community 98 - "Weights IO Tests"
Cohesion: 0.19
Nodes (17): Round-trip and validation tests for weights_io.py (Paso 9b)., test_comments_and_blank_lines_are_ignored(), test_defaults_round_trip_without_loss(), test_missing_keys_fall_back_to_defaults(), test_non_integer_value_is_rejected(), test_out_of_range_value_is_rejected(), test_round_trip_preserves_negative_and_zero_values(), test_unknown_key_is_rejected() (+9 more)

### Community 99 - "tk-play Session Metadata"
Cohesion: 0.25
Nodes (18): color_token(), extract_string(), parse(), path_for(), read(), reading_a_malformed_companion_is_none_not_an_error(), reading_a_missing_companion_is_none_not_an_error(), reads_the_real_archived_external_session_companion_file() (+10 more)

### Community 100 - "tkformats Self-play Tests"
Cohesion: 0.29
Nodes (18): ValueError, A corrupt, truncated, or different-format/version `.tksp` self-play file., TkspError, _pack_record(), _pack_record_v2(), Path, Tests for `tkformats.selfplay_dataset`'s pure format reader. Moved here from…, test_bad_checksum_is_rejected() (+10 more)

### Community 101 - "Search Core Loop"
Cohesion: 0.13
Nodes (13): atomic, Algo, CHECK_EVERY, INF, Iteration, MAX_PLY, Options, Default (+5 more)

### Community 102 - "NNUE Search Benchmark"
Cohesion: 0.16
Nodes (17): bench_search_nnue(), BESTEMSHI_NET, corpus(), DEPTH, HASH_MB, KAZAKH_NET, network(), options() (+9 more)

### Community 103 - "Workspace Crate Dependencies"
Cohesion: 0.35
Nodes (18): tk-formats, tk-agents, tk-arena, tk-arena-cli, tk-book, tk-clock, tk-core, tk-engine (+10 more)

### Community 104 - "Tablebase Brute-Force Solve"
Cohesion: 0.20
Nodes (17): brute_force_reachable_values(), hand_verified_ground_truth_at_s3(), hand_verified_ground_truth_on_a_threshold_reachable_toy_ruleset(), result_does_not_depend_on_any_remaining_processing_order_choice(), HashMap, Outcome, Position, solve_all_kazan_layers() (+9 more)

### Community 105 - "Bridge Fixture Generation"
Cohesion: 0.18
Nodes (15): gzip, main(), pick(), Path, Rebuilds ``tests/data/fixture-games.tkn.gz`` from the local arena results. Run…, test_fixture_games_replay_exactly(), iter_games(), _open() (+7 more)

### Community 106 - "Move Generation Benchmarks"
Cohesion: 0.30
Nodes (16): bench_compute_key(), bench_legal_moves(), bench_make_unmake(), bench_perft(), benches(), corpora(), move_count(), PERFT_DEPTH (+8 more)

### Community 107 - "Bridge Env Mapping Tests"
Cohesion: 0.17
Nodes (15): copy, assert_env_matches(), bestmoves(), fixture, Position, Tests of the TKP bridge: env state mapping, the Kazakh env subclass and a real…, Regression for a reviewer-found crash: with `ParallelLeaves value 1` (single-…, Their env and ours agree while no stone touches a tuzdik and nobody is left… (+7 more)

### Community 108 - "Core Board Display"
Cohesion: 0.16
Nodes (9): board_renders(), BoardDisplay, initial_positions_conserve_stones(), Outcome, Display, Self, String, tuzdik_index_points_into_the_rival_row() (+1 more)

### Community 109 - "Evaluation Design Concepts"
Cohesion: 0.18
Nodes (17): ADR 0012: Linear-feature Evaluation, Weights File, Terminal Value, Linear-feature Evaluation, SPSA Tuning (negative result), Terminal Value Convention (kazans as-is), Texel Tuning (logistic regression on self-play data), Weights File Format (flat YAML subset), Workspace Architecture, data/ vs experiments/ Split (+9 more)

### Community 110 - "Ruleset Variant Concepts"
Cohesion: 0.16
Nodes (17): Rules: togyzqumalaq (Kazakh), Atsyrau end condition, Capture rule, Sowing rule, Tuzdik rule, Rules: toguz korgool (Kyrgyz), capture_leaves_one field, docs/rules-open-questions.md (+9 more)

### Community 111 - "Texel Recovery Tests"
Cohesion: 0.16
Nodes (13): base_weights_yaml(), dataset_csv(), fixture, Checks that texel.py actually recovers known weights from a synthetic dataset…, test_fit_weights_recovers_true_weights_reasonably(), test_run_end_to_end_writes_expected_yaml(), Cross-checks against the real file the Rust side ships, so this module stays…, test_load_and_save_weights_file_round_trip() (+5 more)

### Community 112 - "Perft Depth Tests"
Cohesion: 0.18
Nodes (16): RangeInclusive, BESTEMSHI, bestemshi_depths_11_to_14(), bestemshi_depths_1_to_10(), check(), exactly_1391_games_end_at_ply_11_and_four_of_them_88_10(), KAZAKH, kazakh_depth_10() (+8 more)

### Community 113 - "tk-play Manual Report"
Cohesion: 0.15
Nodes (14): save_external_json(), civil_from_unix(), game_is_over(), history_notations(), manual_report_renders_the_expected_sections(), manual_session_base_name(), Game, SystemTime (+6 more)

### Community 114 - "Search Component Benchmarks"
Cohesion: 0.21
Nodes (15): bench_components(), bench_search(), COMPONENTS_DEPTH, corpus(), DEPTH, HASH_MB, options(), Criterion (+7 more)

### Community 115 - "Tablebase Layer Consistency"
Cohesion: 0.28
Nodes (13): absolute_score(), check_one(), Checked, kazan_picks(), LayerCache, random_idx_picks(), HashMap, Position (+5 more)

### Community 116 - "PlayStrategy TKN Export Tests"
Cohesion: 0.20
Nodes (13): date, datetime, blank_game(), ``tkn_out.game_to_tkn`` for the terminations that ``tk-core`` cannot see., test_aborted_is_a_star_with_no_termination(), test_draw_is_a_half_point_agreed_draw(), test_outoftime_maps_to_the_timeout_termination(), test_real_game_matches_the_expected_tkn_byte_for_byte() (+5 more)

### Community 117 - "Tablebase Symmetry & Time Plan"
Cohesion: 0.13
Nodes (16): crates/tk-tablebase, Turn symmetry in tablebase index, Time management plan, Adaptive ClockManager (ADR 0017 D5), clock_budget_trivial manager, Policy blind to the position — biggest observed waste, Tablebase format (tk-tablebase, ADR 0014), Canonical index (compositions bijection) (+8 more)

### Community 118 - "Docs Conventions & Batch Inference"
Cohesion: 0.25
Nodes (15): ADR 0021 (repository conventions, no backward compatibility D7, English docs D1), Batch inference in search_gumbel: 2.0-2.2x gain in network-bound regime (item 1.2), docs-writer agent, experiment-runner agent, ADR 0019 measurement protocol (screening + decision stage), implementer agent, perf-optimizer agent, Measure-first optimisation method (+7 more)

### Community 119 - "Core New Game Defaults"
Cohesion: 0.28
Nodes (4): Default, Option, Self, Ruleset

### Community 120 - "TKP Protocol Formatting"
Cohesion: 0.22
Nodes (7): parse_field(), parse_u64(), Err, Formatter, Result, Self, T

### Community 121 - "Adaptive Clock & TKP Anomaly"
Cohesion: 0.18
Nodes (15): ADR 0017: Competitive Engine (Network in tk-engine, Time Management), ClockManager::Adaptive, NetFile TKP Option, +62.0 Elo TKP-vs-in-process Anomaly (resolved as noise), ADR 0021: Documentation and Repository Conventions, EarlyStopHeuristic (kept, off by default), No Backward Compatibility Policy (D7), ADR 0022: Repository Layout (+7 more)

### Community 122 - "Rules Invariant Fuzzing"
Cohesion: 0.25
Nodes (13): hashmap, assert_outcome_is_consistent(), assert_per_move_invariants(), check_and_advance(), conservation_fuzz(), conservation_holds_for_rule_variants_perft_never_exercises(), conservation_holds_over_ten_thousand_random_games_per_ruleset(), make_unmake_roundtrips_bit_for_bit_over_a_million_positions() (+5 more)

### Community 123 - "tk-play Game Analysis"
Cohesion: 0.26
Nodes (13): analyse_one_game(), AnalyseConfig, choose(), PlyInfo, Game, Option, PathBuf, Position (+5 more)

### Community 124 - "tk-play Frontend Options JS"
Cohesion: 0.23
Nodes (12): setChecked(), setDisabled(), setOptions(), setValue(), bookOptions(), externalSaveDisabled(), hintDisabled(), resignDisabled() (+4 more)

### Community 125 - "MCTS Options"
Cohesion: 0.14
Nodes (10): atomicbool, EarlyStopHeuristic, Q_RANGE_EPSILON, QScale, .IDENTITY, IntoIterator, Item, Self (+2 more)

### Community 126 - "NNUE Encode Benchmark"
Cohesion: 0.23
Nodes (13): bench_encode(), bench_nnue(), BESTEMSHI_NET, KAZAKH_NET, network(), report_move_deltas(), Criterion, Position (+5 more)

### Community 127 - "Tablebase Cross-Check Tests"
Cohesion: 0.21
Nodes (11): IdxPick, KazanPick, load_samples(), Option, Position, Vec, Sample, solve_value() (+3 more)

### Community 128 - "Agent Book Picking"
Cohesion: 0.26
Nodes (9): every_entry_can_still_be_picked_with_a_moderate_weight_gap(), negative_weights_do_not_panic(), pick(), pick_with_temperature(), Entry, same_seed_picks_the_same_sequence(), the_best_weighted_entry_is_picked_far_more_often(), the_best_weighted_entry_is_still_favoured_with_tight_weights() (+1 more)

### Community 129 - "MCTS Agent Wrapper"
Cohesion: 0.29
Nodes (9): always_plays_a_legal_move(), DEFAULT_C, DEFAULT_SIMULATIONS, MctsAgent, new_game_resets_the_rollout_generator(), nodes_budget_caps_reported_nodes(), Position, Self (+1 more)

### Community 130 - "Book Move Choice"
Cohesion: 0.23
Nodes (12): DEFAULT_TEMPERATURE_STONES, no_recorded_move_is_ever_impossible(), probabilities(), probabilities_sum_to_one_and_favour_the_best(), Entry, Vec, SHARE_SCALE, shares() (+4 more)

### Community 131 - "NNUE Quantization Constants"
Cohesion: 0.14
Nodes (10): EXPECTED_HIDDEN, EXPECTED_INPUT_LEN, HIDDEN_1, HIDDEN_2, HIDDEN_3, OUTPUT, QSCALE, quantize_bias() (+2 more)

### Community 132 - "NNUE Weight Loading Checks"
Cohesion: 0.26
Nodes (12): check_shape(), f32_data(), NnueError, quantize_weight(), Display, Error, Formatter, Result (+4 more)

### Community 133 - "Measurement Protocol & Batching"
Cohesion: 0.14
Nodes (14): ADR 0019 (Measurement Protocol), az Agent, az-p7-gen6.onnx Network, Batched Inference, Network-Bound Search Regime, Nodes-to-Elo Slope, Roadmap Item 1.2 Closing (Batched Inference), Terminal Search Regime (+6 more)

### Community 134 - "Repo Layout & Changelog"
Cohesion: 0.17
Nodes (12): ADR 0022 (repository layout reorganisation), tk-play web board (index.html), tk-play frontend main.js module, Phase 1 — Arena and baseline agents, Phase 3 — Endgame tablebases via retrograde analysis, Phase 6 — Competitive consolidation, Repository layout reorganisation (2026-09-20), tk-arena-cli binary (+4 more)

### Community 135 - "tk-play Book View"
Cohesion: 0.22
Nodes (12): book_view_json(), BookMoveInfo, BookViewSnapshot, Option, Path, Result, RulesetTag, String (+4 more)

### Community 136 - "Bridge Rules Validation Tests"
Cohesion: 0.17
Nodes (5): concurrent_futures, local_tkn, Validates ``kazakh_rules`` against games written by the Rust core., _replay_file(), test_every_local_tkn_replays_exactly()

### Community 137 - "Book Load & Save"
Cohesion: 0.19
Nodes (10): AsRef, Path, Result, Self, BookError, Display, Error, Formatter (+2 more)

### Community 138 - "Tablebase Mirror Probe"
Cohesion: 0.29
Nodes (8): mirror_tuzdik_key(), mirror_tuzdik_key_is_its_own_inverse(), Probe, HashMap, Option, Position, Vec, TuzdikCache

### Community 139 - "PlayStrategy Move Translation Tests"
Cohesion: 0.19
Nodes (9): parametrize, load(), Path, Move translation against real PlayStrategy games and the rules port., test_any_legal_ps_move_falls_back_to_the_first_legal_pit(), test_malformed_squares_are_rejected(), test_real_game_replays_and_ends_like_playstrategy(), test_replay_rejects_moves_after_the_end() (+1 more)

### Community 140 - "tk-play JSON Escaping"
Cohesion: 0.21
Nodes (8): escape(), opt_string(), Option, String, string(), string_array(), u8_array(), S

### Community 141 - "tk-play Analysis Tests"
Cohesion: 0.21
Nodes (10): analyse_produces_one_line_per_played_move(), analyse_rejects_an_out_of_range_game_index(), fabricate_short_game(), Path, build_fake_engine(), fake_engine_path(), Path, PathBuf (+2 more)

### Community 142 - "Tablebase Search Frontier"
Cohesion: 0.23
Nodes (9): Frontier, Option, Position, Self, Eq, Ord, Ordering, PartialEq (+1 more)

### Community 143 - "Phase 2 & Project Map"
Cohesion: 0.27
Nodes (12): Phase 2 — Classical search engine, bug-hunter agent, Root-cause debugging protocol, CLAUDE.md project map, Goal: strongest engine at every time control (Gonza, 2026-09-20), tk-arena crate, tk-clock crate, tk-eval crate (+4 more)

### Community 144 - "Phase 4-5 & Contributing Docs"
Cohesion: 0.21
Nodes (11): Phase 4 — NNUE, Phase 5 — Neural agents via self-play, experiments/ELO.md, Feature issue template (Propuesta), Pull request template, CI python job, python/az (network training), python/nnue (NNUE training) (+3 more)

### Community 145 - "Agent Contract & Arena Design"
Cohesion: 0.21
Nodes (12): commit ea450f7 (Sprt::min_pairs fix), ADR 0009 — Agent contract and Score in hundredths of a stone, ADR 0010 — Arena: referee, pairing, pentanomial, SPRT, results format, experiments/results/fase2-eval-tuzdik-arena-1000.json, tk-arena crate (referee, tournaments, statistics), Pentanomial statistics (score, variance, Elo CI), Referee::play (game loop, forfeits, timing), Sprt (GSPRT, min_pairs safeguard) (+4 more)

### Community 146 - "Random Agent"
Cohesion: 0.23
Nodes (5): play_n_moves(), RandomAgent, Position, Self, Vec

### Community 147 - "NNUE Format & Dataset"
Cohesion: 0.23
Nodes (12): ADR 0015: NNUE, NNUE Dataset Format (.tkds), Evaluator Abstraction (Option<QuantizedNetwork>), NNUE Quantization Scheme (QSCALE), SIMD/unsafe Decision (Layer::dot), tk-selfplay binary, python/az training project, python/nnue training project (+4 more)

### Community 148 - "Bridge Kazakh Rules Port"
Cohesion: 0.17
Nodes (7): from_tkfen(), Outcome, Pure-Python port of the tk-core rules for ``Ruleset::kazakh()``. A literal…, Winner (``"white"``, ``"black"`` or ``"draw"``), ``(white, black)`` score and…, Stone margin from White's point of view., to_tkfen(), tk-core

### Community 149 - "PlayStrategy Bot ADR & Agents"
Cohesion: 0.24
Nodes (9): ADR 0020 (PlayStrategy bot), rules-researcher agent, test-writer agent, python/alphazero-bridge, python/playstrategy-bot (Priapo bot), Project direction: strongest open engine in the world, +62.0 Elo TKP engine anomaly (unexplained), alpha_zero_toguz_Qumalaq (Eraly-ml fork) (+1 more)

### Community 150 - "tk-play Capture Gains"
Cohesion: 0.25
Nodes (9): gains_json(), a_capture_is_attributed_to_the_pit_the_last_stone_landed_on(), a_quiet_move_gains_nothing(), Gain, GainKind, of_move(), Position, Vec (+1 more)

### Community 151 - "tk-play Manual Report Types"
Cohesion: 0.33
Nodes (10): Active, ExternalMeta, ManualReport, NewGameRequest, ResumeGameRequest, rival_label(), RivalLevel, Instant (+2 more)

### Community 152 - "Core CRC32 Checksum"
Cohesion: 0.31
Nodes (5): crc32(), incremental_matches_one_shot(), Default, Self, table()

### Community 153 - "Tuning Synthetic Data"
Cohesion: 0.24
Nodes (10): csv, _draw_features(), generate(), _main(), ndarray, Path, Synthetic `tk-tools dataset` CSV generator, used only while the real dataset…, Returns `n_rows` synthetic dataset rows as dicts keyed by `CSV_HEADER`. (+2 more)

### Community 154 - "TKP Protocol & External Engines"
Cohesion: 0.24
Nodes (11): ADR 0013: TKP Protocol and External Engines, Fairy-Stockfish Adapter (never built), Info::policy Field, Abylai Nurske's AI (2:0 vs International Masters), alpha_zero_toguz_Qumalaq (third-party engine), External Contenders Survey, Fairy-Stockfish, gym-togyzkumalak (Gym env, MIT) (+3 more)

### Community 155 - "Process Agent & PlayStrategy Bridge"
Cohesion: 0.25
Nodes (11): ProcessAgent, TKP Protocol, ADR 0020: PlayStrategy Bot, PlayStrategy Bot Bridge (python/playstrategy-bot), Priapo (BOT account), python/alphazero-bridge (tkp_bridge.py), python/playstrategy-bot, tk-arena crate (+3 more)

### Community 156 - "Retrograde Tablebase Theory"
Cohesion: 0.24
Nodes (11): ADR 0014: Endgame Tablebases via Retrograde Analysis, Canonical Index Function, Everett 1957 (Recursive Games), Fixed-point Engine (SCC + Jacobi Value Iteration), Retrograde Analysis (Awari pattern), Romein & Bal 2003 (Awari solved), TuzdikKey, tk-tablebase crate (+3 more)

### Community 157 - "Gumbel AlphaZero Design"
Cohesion: 0.20
Nodes (11): ADR 0016: MCTS/UCT, Policy/Value/Margin Network, Gumbel AlphaZero, Danihelka et al. 2022, Policy Improvement by Planning with Gumbel (ICLR), Gumbel top-k + Sequential Halving, LeafEvaluator Trait, normalise_q Option, Anytime Round Sizing (fits-the-clock instead of blind doubling), A1 Dispersion Anomaly (unresolved), ADR 0019: Measurement Protocol and Model Selection (+3 more)

### Community 158 - "External Engine Batching Practice"
Cohesion: 0.22
Nodes (11): Batched Inference (candidate-axis batching), Three Separate Quantities: Search Quality, Speed, Strength, Cross-game Batching (design principle), cutechess-cli, External Engine Practice (Chess/Go), fishtest (Stockfish testing framework), Game Adjudication (resign/draw rules in engine testing), KataGo (+3 more)

### Community 159 - "Self-play CLI Options"
Cohesion: 0.33
Nodes (10): Cli, eval_source_from_cli(), eval_source_from_cli_accepts_rollout_only(), main(), Option, PathBuf, Result, String (+2 more)

### Community 160 - "NNUE Dataset Labeling CLI"
Cohesion: 0.36
Nodes (9): label_position(), records_for_opening(), Option, Path, Position, Record, Vec, run() (+1 more)

### Community 161 - "Minimax Solver Tests"
Cohesion: 0.22
Nodes (6): exhaustive_minimax(), Option, Position, solves_a_position_that_needs_three_plies(), THREE_PLY_TKFEN, TRIVIAL_TKFEN

### Community 162 - "Agent RNG"
Cohesion: 0.22
Nodes (5): below_one_is_always_zero(), mix(), Self, splitmix64_matches_the_known_sequence_for_seed_zero(), super

### Community 163 - "NNUE Forward Pass"
Cohesion: 0.33
Nodes (5): forward_clipped_relu_rescales_and_clamps_into_the_caller_buffer(), Layer, quantize_unit(), QuantizedNetwork, Position

### Community 164 - "tk-tools Book Build"
Cohesion: 0.33
Nodes (8): agentspec, Path, RulesetTag, TimeControl, ruleset_for_tag(), run_build(), run_stat(), instant

### Community 165 - "Opening Book Design"
Cohesion: 0.31
Nodes (9): ADR 0018: Opening Book, Best-first Book Construction, ab / ab-classic / ab-nnue Agent, tk-tools binary, tk-agents crate, tk-book crate, tk-search crate, uct / mcts Agent (baseline) (+1 more)

### Community 166 - "External Anchor Findings"
Cohesion: 0.22
Nodes (9): AI Difficulty Level Lock Finding, AlphaZero TKP Bridge External Anchor, Guest AI Cache Non-Independence Finding, Cross-Engine Rules Verification, tk-core, Toguz Arena External Anchor Attempt, Toguz Arena (toguzkumalak.com), alphazero-bridge (Python Subproject) (+1 more)

### Community 167 - "AZ Campaign Plotting"
Cohesion: 0.28
Nodes (8): matplotlib, matplotlib_pyplot, load_campaign(), main(), Path, Grafica de la campana de autojuego AlphaZero (Fase 5, ADR 0016). Lee…, Devuelve [(etiqueta, elo, ic_bajo, ic_alto)], con la red de partida delante., render()

### Community 168 - "Bot Stop Event Test Helper"
Cohesion: 0.28
Nodes (5): A ``threading.Event`` stand-in that records every wait and stops the loop once…, RecordingStop, __init__(), test_idle_event_stream_backs_off_instead_of_reconnecting_every_second(), __init__()

### Community 169 - "tk-tools Test Fixtures"
Cohesion: 0.29
Nodes (6): build_position(), non_trivial_kazan_blanco_range(), PathBuf, Position, tablebases_dir(), decode

### Community 170 - "Dummy ONNX Fixture Generator"
Cohesion: 0.29
Nodes (5): DummyPolicyValueMarginNet, main(), Tensor, Generates the throwaway fixture network `dummy.onnx` for `tk-net`'s tests (Fase…, `INPUT_LEN -> HIDDEN -> {policy: 9, value: 1 (tanh), margin: 1}`.

### Community 171 - "AB Agents & NNUE Encoding"
Cohesion: 0.25
Nodes (8): ab-classic agent, ab-nnue agent, QSCALE quantization scale decision, tk-nnue crate, NNUE input encoding (Phase 4, Step 2), Canonicalization relative to side to move, tk_nnue::encoding module, root_value mixed value target

### Community 172 - "Gumbel Search Constants"
Cohesion: 0.25
Nodes (8): ADR 0019 (Measurement Protocol), az-p7-gen6.onnx Network, c_puct Constant, c_scale Constant, c_visit Constant, m Constant, Roadmap Item 1.3 (Gumbel Constants Sweep), SPRT Screening Protocol

### Community 173 - "tk-arena-cli Tests"
Cohesion: 0.48
Nodes (5): read_report(), Path, String, run_ok(), same_seed_produces_the_same_result_with_one_or_two_threads()

### Community 174 - "Phase 0 & CI Workflow"
Cohesion: 0.29
Nodes (7): Phase 0 — Rules core, verifier agent, Bug issue template (Fallo), CI workflow (ci.yml), CI rust job, CI slow-tests job, tk-core crate

### Community 175 - "NNUE Metadata Checks"
Cohesion: 0.29
Nodes (6): check_metadata(), AsRef, HashMap, Path, Self, String

### Community 176 - "NNUE Fixture Notes"
Cohesion: 0.29
Nodes (7): NNUE correspondence fixtures notes, reference_cases.bin (300 encoded input/output test cases), reference.safetensors (frozen PyTorch weights fixture), data/datasets/bestemshi/selfplay-v1.tkds, Bestemshi checkpoint nnue-v1.pt (first training round), ADR 0015 — NNUE, tk_nnue::encoding::encode

### Community 177 - "MCTS PUCT Child Selection"
Cohesion: 0.38
Nodes (7): best_child(), puct_needs_the_q_term_to_predict_the_winner_when_visited(), puct_selects_the_child_with_higher_formula_value(), root_with_two_children(), Node, Vec, uct_selects_the_child_with_higher_formula_value()

### Community 178 - "AZ Campaign Chart Findings"
Cohesion: 0.38
Nodes (7): ab-nnue fixed anchor agent, az-gen13 outlier generation point (noise), az-gen7 (champion) generation point, Campaign series (32 pairs per generation), az self-play campaign Elo chart (dark), Generations 12-15 as a second batch restarted from az-gen7, Repeat-with-new-data series (60 pairs)

### Community 179 - "tk-agents Crate Root"
Cohesion: 0.33
Nodes (5): abagent, azagent, mctsagent, networkevaluator, rng

### Community 180 - "tk-play Board Rendering"
Cohesion: 0.47
Nodes (5): labels_the_human_row_correctly_for_black(), render(), renders_the_initial_position_for_white(), Position, String

### Community 181 - "tk-tools Mismatch Debug"
Cohesion: 0.33
Nodes (5): Mismatch, Debug, Formatter, Result, String

### Community 182 - "MCTS Node Arena Tests"
Cohesion: 0.40
Nodes (6): assert_node_arenas_match_exactly(), BatchSizeSpy, E, Node, Vec, run_gumbel_round_candidate_major()

### Community 183 - "AZ External Games & Analysis"
Cohesion: 0.40
Nodes (6): az-gen7.onnx Network, ExternalMeta::gonza_color, tk-play analyse, TogyzQumalaq Pro (Mobile App), Victory vs TogyzQumalaq Pro, Applying Self-Play RL to Kazakh Board Games (Zhussupova 2026)

### Community 184 - "Phase 7 Measurement Cycle"
Cohesion: 0.40
Nodes (5): ADR 0019 (measurement protocol, SPRT), Phase 7 — Measurement cycle and self-play campaign, KataGo-style gated training loop (ADR 0019 D7), Champion network az-p7-gen6.onnx, tk-agents crate

### Community 185 - "NNUE Correspondence Tests"
Cohesion: 0.40
Nodes (3): CASE_LEN, input_len, quantizednetwork

### Community 187 - "Core MoveList Iterator"
Cohesion: 0.50
Nodes (3): &'a MoveList, IntoIter, IntoIterator

### Community 188 - "MCTS Children Iterator"
Cohesion: 0.50
Nodes (3): &'a Children, IntoIter, IntoIterator

### Community 189 - "Search NNUE Loading"
Cohesion: 0.50
Nodes (3): AsRef, Path, Result

### Community 190 - "AZ Elo Chart (Light Theme)"
Cohesion: 0.67
Nodes (4): ab-nnue fixed anchor agent, Self-play generation (generación de autojuego) axis, az agent (self-play network under evaluation), az Elo Bell Curve vs ab-nnue (light theme)

### Community 191 - "Roadmap 1.7 Round Sizing"
Cohesion: 0.50
Nodes (4): Roadmap Item 1.7 (Round Sizing at Clock), search_gumbel Round Sizing, tk-engine, Round-Cut Waste Model

### Community 192 - "Experiment Records Index"
Cohesion: 0.50
Nodes (4): experiments/az-training.md, experiments/ELO.md, experiments/results Index, tk-arena-cli JSON Result Schema

### Community 193 - "External App & Rules Questions"
Cohesion: 0.50
Nodes (4): Toguz Kumalak Master Pro (App), Master Pro Measurement Protocol, docs/rules-open-questions.md, tk-play

## Ambiguous Edges - Review These
- `test-writer agent` → `ADR 0020 (PlayStrategy bot)`  [AMBIGUOUS]
  .claude/agents/test-writer.md · relation: references
- `ADR 0018: Opening Book` → `Toguz Kumalak Master / Master Pro (closed champion program)`  [AMBIGUOUS]
  docs/adr/0018-libro-de-aperturas.md · relation: references

## Knowledge Gaps
- **331 isolated node(s):** `MAX_BODY_BYTES`, `MAX_HEADERS`, `MAX_HEADER_LINE_BYTES`, `CSS`, `JS` (+326 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1254 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **21 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **What is the exact relationship between `test-writer agent` and `ADR 0020 (PlayStrategy bot)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `ADR 0018: Opening Book` and `Toguz Kumalak Master / Master Pro (closed champion program)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **Why does `Ruleset` connect `Core New Game Defaults` to `Eval Dataset Building`, `AlphaZero Agent & Book`, `tk-play HTTP Server`, `MCTS Agent Wrapper`, `Core Game & TKN Parsing`, `tk-play Book View`, `Self-play Dataset Format`, `Gumbel MCTS Session Tests`, `Arena Tournament & Agents`, `Tablebase Canonical Index`, `Tablebase Mirror Probe`, `Core Rules & Sowing`, `Random Agent`, `Self-play Binary`, `TKP Protocol Server`, `tk-tools CLI`, `tk-play Capture Gains`, `tk-play Manual Report Types`, `Arena Test Agents`, `tk-play Asset Discovery`, `Core Color & Move Parsing`, `NNUE Dataset Format`, `NNUE Dataset Labeling CLI`, `Minimax Solver Tests`, `TKP Engine Process Spawn`, `Core Move Notation`, `tk-tools Book Build`, `NNUE Forward Pass`, `Arena Referee`, `Gumbel Search Report`, `tk-tools Test Fixtures`, `ORT Thread Scaling Bench`, `MCTS Benchmarks`, `tk-engine TKP Arena Tests`, `Core Notation Round-Trip`, `tk-play Board Rendering`, `TKP Protocol Messages`, `MCTS Node Arena Tests`, `Tablebase Tuzdik Key Decode`, `MCTS Searcher`, `Core Perft`, `Book Byte Encoding`, `tk-engine Binary Entry`, `Gumbel Round Waste Bench`, `Search Cancellation Primitives`, `MCTS Leaf Evaluator`, `Tablebase Stats CLI`, `AB Classic Agent`, `Agent Net Evaluation`, `tk-play Move Handling`, `Core Ruleset Definitions`, `Net Eval Loading`, `tk-play Discovery Options`, `Search Integration Tests`, `Search Eval Benchmarks`, `NNUE Input Encoding`, `Greedy Agents`, `MCTS Node`, `Tablebase Consistency Tests`, `Notation Integration Tests`, `Process Agent Handshake Tests`, `NNUE Search Benchmark`, `Tablebase Brute-Force Solve`, `Move Generation Benchmarks`, `Core Board Display`, `Perft Depth Tests`, `tk-play Manual Report`, `Search Component Benchmarks`, `Tablebase Layer Consistency`, `Rules Invariant Fuzzing`, `NNUE Encode Benchmark`, `Tablebase Cross-Check Tests`?**
  _High betweenness centrality (0.136) - this node is a cross-community bridge._
- **Why does `ADR 0011 — Classical search: PVS, TT, ordering, domain extension` connect `ADRs: Position, Zobrist, Endgame, Search, TKP` to `ADRs: Arena, TKP, Tablebase, NNUE, Gumbel`, `ADRs: Workspace, Ruleset, Move, Perft, Notation`, `tk-engine TKP Arena Tests`, `Agent Contract & Arena Design`, `Search Eval Benchmarks`, `Eval Weight Configs`?**
  _High betweenness centrality (0.039) - this node is a cross-community bridge._
- **Why does `tk-search crate (alpha-beta / MCTS search)` connect `Search Eval Benchmarks` to `Eval Dataset Building`, `NNUE Dataset Labeling CLI`, `AB Classic Agent`, `NNUE Search Benchmark`, `ADRs: Position, Zobrist, Endgame, Search, TKP`, `Agent Spec & AB Variants`, `Search Component Benchmarks`, `Agent Contract & Arena Design`, `Search Integration Tests`, `tk-tools CLI`, `tk-engine Binary Entry`?**
  _High betweenness centrality (0.036) - this node is a cross-community bridge._
- **What connects `MAX_BODY_BYTES`, `MAX_HEADERS`, `MAX_HEADER_LINE_BYTES` to the rest of the system?**
  _331 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Eval Dataset Building` be split into smaller, more focused modules?**
  _Cohesion score 0.05078855920876771 - nodes in this community are weakly interconnected._