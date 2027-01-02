// Pure per-hand pinch-hold detector for the gesture ask path.
// No timers or React here: callers feed tracking snapshots with an explicit clock.

export const ASK_HOLD_MS = 700;
// Tracking positions use normalized [-1, 1] axes. 0.06 is about 3% of the
// viewport width (0.12 would be 6%), chosen to reject pinch drags while
// tolerating tracking jitter during a deliberate hold.
export const ASK_DRIFT_TOLERANCE = 0.06;

export type AskHandSide = 'left' | 'right';
export type AskHoldState = 'idle' | 'holding' | 'suppressed' | 'fired';

export interface AskHandSnapshot {
  detected: boolean;
  gesture: string;
  position: { x: number; y: number };
}

export interface AskHandsSnapshot {
  left: AskHandSnapshot | null;
  right: AskHandSnapshot | null;
}

export type AskOccupancy = Record<AskHandSide, boolean>;

interface HandHold {
  state: AskHoldState;
  origin: { x: number; y: number } | null;
  startedAt: number | null;
}

const SIDES: readonly AskHandSide[] = ['left', 'right'];

function createHandHold(): HandHold {
  return { state: 'idle', origin: null, startedAt: null };
}

function isPinching(hand: AskHandSnapshot | null | undefined): hand is AskHandSnapshot {
  return Boolean(
    hand &&
      hand.detected &&
      hand.gesture === 'pinch' &&
      hand.position &&
      Number.isFinite(hand.position.x) &&
      Number.isFinite(hand.position.y)
  );
}

export class AskHoldDetector {
  private holds: Record<AskHandSide, HandHold> = {
    left: createHandHold(),
    right: createHandHold(),
  };

  /**
   * Feed the latest tracking snapshot.
   *
   * A pinch begins holding only on empty space. Occupancy or drift at any point
   * suppresses that pinch until release; a fired pinch also stays fired until
   * release so holding longer cannot retrigger.
   */
  observe(hands: AskHandsSnapshot, now: number, occupied: AskOccupancy): void {
    for (const side of SIDES) {
      const hold = this.holds[side];
      const hand = hands[side];

      if (!isPinching(hand)) {
        this.resetSide(side);
        continue;
      }

      if (hold.state === 'holding') {
        if (occupied[side]) {
          this.suppress(side);
          continue;
        }
        if (hold.origin && hold.startedAt !== null) {
          const dx = hand.position.x - hold.origin.x;
          const dy = hand.position.y - hold.origin.y;
          if (Math.hypot(dx, dy) > ASK_DRIFT_TOLERANCE) {
            this.suppress(side);
          }
        }
        continue;
      }

      if (hold.state === 'idle') {
        if (occupied[side]) {
          this.suppress(side);
        } else {
          hold.state = 'holding';
          hold.origin = { x: hand.position.x, y: hand.position.y };
          hold.startedAt = now;
        }
      }
      // suppressed and fired persist while the pinch continues.
    }
  }

  /** Mark a held pinch as fired once its threshold has elapsed. */
  tryFire(side: AskHandSide, now: number): boolean {
    const hold = this.holds[side];
    if (hold.state !== 'holding' || hold.startedAt === null) {
      return false;
    }
    if (now - hold.startedAt < ASK_HOLD_MS) {
      return false;
    }
    hold.state = 'fired';
    hold.origin = null;
    hold.startedAt = null;
    return true;
  }

  getState(side: AskHandSide): AskHoldState {
    return this.holds[side].state;
  }

  /** Absolute time at which a currently held pinch becomes eligible to fire. */
  getDeadline(side: AskHandSide): number | null {
    const hold = this.holds[side];
    if (hold.state !== 'holding' || hold.startedAt === null) {
      return null;
    }
    return hold.startedAt + ASK_HOLD_MS;
  }

  resetSide(side: AskHandSide): void {
    this.holds[side] = createHandHold();
  }

  reset(): void {
    this.holds.left = createHandHold();
    this.holds.right = createHandHold();
  }

  private suppress(side: AskHandSide): void {
    this.holds[side] = { state: 'suppressed', origin: null, startedAt: null };
  }
}
