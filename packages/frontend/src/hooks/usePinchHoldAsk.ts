import { useEffect } from 'react';
import { useAppStore } from '../app/appStore';
import { useInteractionStore } from '../store/interactionStore';
import { useTrackingStore, type HandData, type TrackingData } from '../store/trackingStore';
import { useVisionStore } from '../vision/visionStore';
import {
  AskHoldDetector,
  type AskHandSide,
  type AskHandsSnapshot,
  type AskOccupancy,
} from '../vision/askPath';

const SIDES: readonly AskHandSide[] = ['left', 'right'];
const BLOCKED_OCCUPANCY: AskOccupancy = { left: true, right: true };

function toSnapshot(hand: HandData | null): AskHandsSnapshot['left'] {
  if (!hand) return null;
  return {
    detected: hand.detected,
    gesture: hand.gesture,
    position: hand.position,
  };
}

function handsFromTracking(tracking: TrackingData | null): AskHandsSnapshot {
  return {
    left: toSnapshot(tracking?.hands?.left ?? null),
    right: toSnapshot(tracking?.hands?.right ?? null),
  };
}

/** Browser tracking that is not running leaves its last snapshot frozen. */
function isTrackingUnavailable(vision: { mode: string; status: string }): boolean {
  return vision.mode === 'browser' && vision.status !== 'running';
}

export function isEditableElementFocused(): boolean {
  if (typeof document === 'undefined') return false;
  const active = document.activeElement as HTMLElement | null;
  if (!active) return false;
  const tag = active.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || active.isContentEditable;
}

/**
 * Opens the ask bar when either hand holds an empty-space pinch for 700 ms.
 * One timeout per active hold; tracking frames stay cheap (no React state).
 */
export function usePinchHoldAsk(): void {
  useEffect(() => {
    const detector = new AskHoldDetector();
    const timers: Record<AskHandSide, ReturnType<typeof setTimeout> | null> = {
      left: null,
      right: null,
    };

    const clearTimer = (side: AskHandSide) => {
      const timer = timers[side];
      if (timer !== null) {
        clearTimeout(timer);
        timers[side] = null;
      }
    };

    const clearTimers = () => {
      for (const side of SIDES) clearTimer(side);
    };

    const observeHands = (now: number, occupancy?: AskOccupancy) => {
      detector.observe(
        handsFromTracking(useTrackingStore.getState().currentTracking),
        now,
        occupancy ?? useInteractionStore.getState().pinchOccupied
      );
    };

    // Suppress every hand that is still pinching when the ask path is blocked.
    // Keeping the detector's fired/suppressed state prevents the same held
    // pinch from re-arming after the bar closes without a release frame.
    const suppressCurrentPinches = () => {
      clearTimers();
      observeHands(Date.now(), BLOCKED_OCCUPANCY);
    };

    const reset = () => {
      clearTimers();
      detector.reset();
    };

    const isBlocked = () => {
      const app = useAppStore.getState();
      const vision = useVisionStore.getState();
      return (
        app.menuOpen ||
        app.askOpen ||
        vision.calibrating ||
        isTrackingUnavailable(vision) ||
        isEditableElementFocused()
      );
    };

    const schedule = (side: AskHandSide, delayMs: number) => {
      clearTimer(side);
      timers[side] = setTimeout(() => {
        timers[side] = null;
        evaluateFire(side);
      }, Math.max(0, delayMs));
    };

    const evaluateFire = (side: AskHandSide) => {
      if (isBlocked()) {
        suppressCurrentPinches();
        return;
      }
      const now = Date.now();
      observeHands(now);

      if (detector.tryFire(side, now)) {
        clearTimers();
        if (!isBlocked()) {
          useAppStore.getState().openAsk('gesture');
        }
        return;
      }

      const deadline = detector.getDeadline(side);
      if (deadline !== null && deadline > now) {
        schedule(side, deadline - now);
      } else if (deadline === null) {
        clearTimer(side);
      }
    };

    const handleFrame = () => {
      if (isBlocked()) {
        suppressCurrentPinches();
        return;
      }
      const now = Date.now();
      observeHands(now);

      for (const side of SIDES) {
        if (detector.getState(side) === 'holding') {
          const deadline = detector.getDeadline(side);
          if (deadline !== null && timers[side] === null) {
            schedule(side, deadline - now);
          }
        } else {
          clearTimer(side);
        }
      }
    };

    const unsubscribeTracking = useTrackingStore.subscribe(handleFrame);
    const unsubscribeInteraction = useInteractionStore.subscribe(handleFrame);
    const unsubscribeApp = useAppStore.subscribe((state, prevState) => {
      if ((state.menuOpen && !prevState.menuOpen) || (state.askOpen && !prevState.askOpen)) {
        suppressCurrentPinches();
      }
    });
    const unsubscribeVision = useVisionStore.subscribe((state, prevState) => {
      if (
        (state.calibrating && !prevState.calibrating) ||
        (isTrackingUnavailable(state) && !isTrackingUnavailable(prevState))
      ) {
        suppressCurrentPinches();
      }
    });
    const handleFocusIn = () => {
      if (isEditableElementFocused()) {
        suppressCurrentPinches();
      }
    };
    document.addEventListener('focusin', handleFocusIn);

    if (isBlocked()) {
      suppressCurrentPinches();
    }

    return () => {
      unsubscribeTracking();
      unsubscribeInteraction();
      unsubscribeApp();
      unsubscribeVision();
      document.removeEventListener('focusin', handleFocusIn);
      reset();
    };
  }, []);
}
