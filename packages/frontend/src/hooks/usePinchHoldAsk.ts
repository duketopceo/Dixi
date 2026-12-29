import { useEffect } from 'react';
import { useAppStore } from '../app/appStore';
import { useInteractionStore } from '../store/interactionStore';
import { useTrackingStore, type HandData, type TrackingData } from '../store/trackingStore';
import { useVisionStore } from '../vision/visionStore';
import {
  AskHoldDetector,
  type AskHandSide,
  type AskHandsSnapshot,
} from '../vision/askPath';

const SIDES: readonly AskHandSide[] = ['left', 'right'];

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
        reset();
        return;
      }
      const now = Date.now();
      detector.observe(
        handsFromTracking(useTrackingStore.getState().currentTracking),
        now,
        useInteractionStore.getState().pinchOccupied
      );

      if (detector.tryFire(side, now)) {
        reset();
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
        reset();
        return;
      }
      const now = Date.now();
      detector.observe(
        handsFromTracking(useTrackingStore.getState().currentTracking),
        now,
        useInteractionStore.getState().pinchOccupied
      );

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
        reset();
      }
    });
    const unsubscribeVision = useVisionStore.subscribe((state, prevState) => {
      if (state.calibrating && !prevState.calibrating) {
        reset();
      }
    });
    const handleFocusIn = () => {
      if (isEditableElementFocused()) {
        reset();
      }
    };
    document.addEventListener('focusin', handleFocusIn);

    if (isBlocked()) {
      reset();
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
