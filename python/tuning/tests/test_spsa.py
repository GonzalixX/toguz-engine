"""Tests for the pure math in spsa.py -- the update rule and gain
schedules -- without ever invoking tk-arena-cli (see the module docstring in
spsa.py for why a real run is out of scope for a test suite).
"""

from __future__ import annotations

import numpy as np

import spsa


def test_gain_schedules_are_positive_and_decreasing():
    a_k, c_k = spsa.gain_schedules(50, spsa.DEFAULT_A, spsa.DEFAULT_C, spsa.DEFAULT_ALPHA, spsa.DEFAULT_GAMMA)
    assert len(a_k) == len(c_k) == 50
    assert np.all(a_k > 0) and np.all(c_k > 0)
    assert np.all(np.diff(a_k) < 0)
    assert np.all(np.diff(c_k) < 0)


def test_spsa_update_is_noop_on_an_even_match():
    theta = np.array([10.0, -5.0, 0.0])
    delta = np.array([1.0, -1.0, 1.0])
    updated = spsa.spsa_update(theta, delta, score_plus_vs_minus=0.5, a_k=1.0, c_k=1.0)
    assert np.allclose(updated, theta)


def test_spsa_update_moves_towards_delta_when_plus_wins():
    theta = np.zeros(3)
    delta = np.array([1.0, -1.0, 1.0])
    updated = spsa.spsa_update(theta, delta, score_plus_vs_minus=1.0, a_k=1.0, c_k=1.0)
    # theta+ = theta + c_k*delta won decisively: the step should move theta
    # in the same direction as delta on every coordinate.
    assert np.all(np.sign(updated - theta) == np.sign(delta))


def test_spsa_update_reverses_when_minus_wins():
    theta = np.zeros(3)
    delta = np.array([1.0, -1.0, 1.0])
    updated = spsa.spsa_update(theta, delta, score_plus_vs_minus=0.0, a_k=1.0, c_k=1.0)
    assert np.all(np.sign(updated - theta) == -np.sign(delta))


def test_spsa_converges_on_a_synthetic_quadratic_objective():
    """Drives the real update rule (not a mock) around a fake `run_match`
    that scores head-to-head matches from a quadratic bowl, and checks the
    iterate gets closer to the optimum -- validates the update rule and gain
    schedule together, independent of tk-arena-cli.

    SPSA only gets one noisy scalar (who won) per iteration for a whole
    parameter vector, so it is intrinsically slow to converge precisely --
    real engine-tuning runs use thousands of matches. `a`/`c`/`scale` and
    the iteration count here are picked purely to make that visible within
    a fast, deterministic unit test (a few thousand numpy-only iterations
    run in well under a second); they are not the CLI's real defaults,
    which assume matches costing real wall-clock time and so must spend
    that budget more carefully (see `spsa.py`'s module docstring).
    """
    rng = np.random.default_rng(7)
    target = np.array([5.0, -3.0, 2.0, 0.0])
    theta = np.array([20.0, 20.0, -20.0, 15.0])
    scale = 1500.0

    def fake_score(theta_plus: np.ndarray, theta_minus: np.ndarray) -> float:
        # "Fitness" = negative squared distance to target; score is which
        # side is closer, squashed to [0, 1] like a real match win rate.
        fit_plus = -np.sum((theta_plus - target) ** 2)
        fit_minus = -np.sum((theta_minus - target) ** 2)
        return float(1.0 / (1.0 + np.exp(-(fit_plus - fit_minus) / scale)))

    iterations = 2000
    a_k_sched, c_k_sched = spsa.gain_schedules(iterations, a=80.0, c=6.0, alpha=spsa.DEFAULT_ALPHA, gamma=spsa.DEFAULT_GAMMA)
    start_dist = float(np.linalg.norm(theta - target))

    for i in range(iterations):
        delta = rng.choice([-1.0, 1.0], size=len(theta))
        theta_plus = theta + c_k_sched[i] * delta
        theta_minus = theta - c_k_sched[i] * delta
        score = fake_score(theta_plus, theta_minus)
        theta = spsa.spsa_update(theta, delta, score, a_k_sched[i], c_k_sched[i])

    end_dist = float(np.linalg.norm(theta - target))
    assert end_dist < start_dist * 0.5
