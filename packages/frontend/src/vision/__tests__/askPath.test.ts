import { describe, expect, it } from 'vitest';
import {
  ASK_DRIFT_TOLERANCE,
  ASK_HOLD_MS,
  AskHoldDetector,
  type AskHandSide,
  type AskHandsSnapshot,
  type AskOccupancy,
} from '../askPath';

const EMPTY: AskOccupancy = { left: false, right: false };

function hands(
  side: AskHandSide,
  x: number,
  y: number,
  gesture = 'pinch',
  detected = true
): AskHandsSnapshot {
  const hand = { detected, gesture, position: { x, y } };
  return {
    left: side === 'left' ? hand : null,
    right: side === 'right' ? hand : null,
  };
}

function occupied(side: AskHandSide): AskOccupancy {
  return side === 'left' ? { left: true, right: false } : { left: false, right: true };
}

describe('AskHoldDetector', () => {
  it('does not fire before 700 ms and fires once at exactly 700 ms', () => {
    const detector = new AskHoldDetector();
    const pinch = hands('right', 0.2, 0.3);

    detector.observe(pinch, 0, EMPTY);
    detector.observe(pinch, ASK_HOLD_MS - 1, EMPTY);
    expect(detector.tryFire('right', ASK_HOLD_MS - 1)).toBe(false);

    detector.observe(pinch, ASK_HOLD_MS, EMPTY);
    expect(detector.tryFire('right', ASK_HOLD_MS)).toBe(true);
    expect(detector.getState('right')).toBe('fired');

    // Holding longer stays fired and never retriggers.
    detector.observe(pinch, ASK_HOLD_MS + 200, EMPTY);
    expect(detector.tryFire('right', ASK_HOLD_MS + 200)).toBe(false);
    expect(detector.tryFire('right', ASK_HOLD_MS + 5000)).toBe(false);
  });

  it('restarts the hold timer after an early release and re-pinch', () => {
    const detector = new AskHoldDetector();
    const pinch = hands('left', 0.4, 0.4);
    const released = hands('left', 0.4, 0.4, 'none');

    detector.observe(pinch, 0, EMPTY);
    detector.observe(released, 400, EMPTY);
    expect(detector.getState('left')).toBe('idle');
    expect(detector.tryFire('left', 400)).toBe(false);

    detector.observe(pinch, 500, EMPTY);
    expect(detector.getDeadline('left')).toBe(500 + ASK_HOLD_MS);
    expect(detector.tryFire('left', 500 + ASK_HOLD_MS - 1)).toBe(false);

    detector.observe(pinch, 500 + ASK_HOLD_MS, EMPTY);
    expect(detector.tryFire('left', 500 + ASK_HOLD_MS)).toBe(true);
  });

  it('suppresses a pinch that starts while the hand is occupied, then allows a later empty pinch', () => {
    const detector = new AskHoldDetector();
    const pinch = hands('right', 0.1, 0.1);

    detector.observe(pinch, 0, occupied('right'));
    expect(detector.getState('right')).toBe('suppressed');
    detector.observe(pinch, ASK_HOLD_MS, occupied('right'));
    expect(detector.tryFire('right', ASK_HOLD_MS)).toBe(false);
    expect(detector.getState('right')).toBe('suppressed');

    detector.observe(hands('right', 0.1, 0.1, 'none'), 800, EMPTY);
    detector.observe(pinch, 900, EMPTY);
    detector.observe(pinch, 900 + ASK_HOLD_MS, EMPTY);
    expect(detector.tryFire('right', 900 + ASK_HOLD_MS)).toBe(true);
  });

  it('stays suppressed for the rest of a pinch once occupancy turns on even if it clears', () => {
    const detector = new AskHoldDetector();
    const pinch = hands('right', 0.1, 0.1);

    detector.observe(pinch, 0, EMPTY);
    expect(detector.getState('right')).toBe('holding');

    detector.observe(pinch, 200, occupied('right'));
    expect(detector.getState('right')).toBe('suppressed');
    expect(detector.getDeadline('right')).toBeNull();

    detector.observe(pinch, 300, EMPTY);
    expect(detector.getState('right')).toBe('suppressed');
    detector.observe(pinch, ASK_HOLD_MS, EMPTY);
    expect(detector.tryFire('right', ASK_HOLD_MS)).toBe(false);
    expect(detector.getState('right')).toBe('suppressed');
  });

  it('suppresses drift beyond the tolerance and fires when within it', () => {
    const suppressed = new AskHoldDetector();
    suppressed.observe(hands('right', 0.1, 0.1), 0, EMPTY);
    suppressed.observe(hands('right', 0.1 + ASK_DRIFT_TOLERANCE + 0.001, 0.1), 300, EMPTY);
    expect(suppressed.getState('right')).toBe('suppressed');
    suppressed.observe(hands('right', 0.1, 0.1), ASK_HOLD_MS, EMPTY);
    expect(suppressed.tryFire('right', ASK_HOLD_MS)).toBe(false);

    const diagonal = new AskHoldDetector();
    diagonal.observe(hands('right', 0.1, 0.1), 0, EMPTY);
    // hypot(0.04, 0.05) is ~0.064, beyond 0.06.
    diagonal.observe(hands('right', 0.14, 0.15), 300, EMPTY);
    expect(diagonal.getState('right')).toBe('suppressed');

    const within = new AskHoldDetector();
    within.observe(hands('right', 0.1, 0.1), 0, EMPTY);
    within.observe(hands('right', 0.16, 0.1), 300, EMPTY);
    expect(within.getState('right')).toBe('holding');
    within.observe(hands('right', 0.16, 0.1), ASK_HOLD_MS, EMPTY);
    expect(within.tryFire('right', ASK_HOLD_MS)).toBe(true);
  });

  it('does not fire when the hand disappears mid-hold', () => {
    const detector = new AskHoldDetector();

    detector.observe(hands('right', 0.2, 0.2), 0, EMPTY);
    detector.observe({ left: null, right: null }, 350, EMPTY);
    expect(detector.getState('right')).toBe('idle');
    expect(detector.getDeadline('right')).toBeNull();
    detector.observe({ left: null, right: null }, ASK_HOLD_MS, EMPTY);
    expect(detector.tryFire('right', ASK_HOLD_MS)).toBe(false);
  });

  it('tracks each hand independently', () => {
    const detector = new AskHoldDetector();
    const both: AskHandsSnapshot = {
      left: { detected: true, gesture: 'pinch', position: { x: 0.2, y: 0.2 } },
      right: { detected: true, gesture: 'pinch', position: { x: 0.8, y: 0.8 } },
    };

    detector.observe(both, 0, occupied('right'));
    expect(detector.getState('left')).toBe('holding');
    expect(detector.getState('right')).toBe('suppressed');

    detector.observe(both, ASK_HOLD_MS, occupied('right'));
    expect(detector.tryFire('left', ASK_HOLD_MS)).toBe(true);
    expect(detector.tryFire('right', ASK_HOLD_MS)).toBe(false);
  });

  it('reset returns both hands to idle and a malformed hand is treated as absent', () => {
    const detector = new AskHoldDetector();
    const both: AskHandsSnapshot = {
      left: { detected: true, gesture: 'pinch', position: { x: 0.2, y: 0.2 } },
      right: { detected: true, gesture: 'pinch', position: { x: 0.8, y: 0.8 } },
    };
    detector.observe(both, 0, EMPTY);
    expect(detector.getState('left')).toBe('holding');
    expect(detector.getState('right')).toBe('holding');
    detector.reset();
    expect(detector.getState('left')).toBe('idle');
    expect(detector.getState('right')).toBe('idle');
    expect(detector.tryFire('left', ASK_HOLD_MS)).toBe(false);

    detector.observe(hands('right', Number.NaN, 0.8), 0, EMPTY);
    expect(detector.getState('right')).toBe('idle');
    detector.observe(hands('right', 0.8, 0.8, 'pinch', false), 0, EMPTY);
    expect(detector.getState('right')).toBe('idle');
  });
});
