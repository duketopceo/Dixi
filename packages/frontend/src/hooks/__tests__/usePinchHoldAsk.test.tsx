import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';
import { usePinchHoldAsk } from '../usePinchHoldAsk';
import { useAppStore, type AskSource } from '../../app/appStore';
import { useTrackingStore, type HandData, type TrackingData } from '../../store/trackingStore';
import { useInteractionStore } from '../../store/interactionStore';
import { useVisionStore } from '../../vision/visionStore';
import { ASK_HOLD_MS } from '../../vision/askPath';

const originalOpenAsk = useAppStore.getState().openAsk;
const BASE_TIME = new Date('2026-01-01T00:00:00.000Z').getTime();

let openAskSpy: Mock<(source: AskSource) => void>;

function hand(gesture: string, x = 0.1, y = 0.1): HandData {
  return {
    detected: true,
    gesture,
    position: { x, y, z: 0 },
    cameraPosition: { x, y },
    confidence: 1,
    timestamp: Date.now(),
  };
}

function tracking(right: HandData | null, left: HandData | null = null): TrackingData {
  return { face: null, body: null, eyes: null, timestamp: Date.now(), hands: { left, right } };
}

function setTracking(right: HandData | null, left: HandData | null = null) {
  act(() => {
    useTrackingStore.getState().setTracking(tracking(right, left));
  });
}

function advance(ms: number) {
  act(() => {
    vi.advanceTimersByTime(ms);
  });
}

describe('usePinchHoldAsk', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(BASE_TIME);
    openAskSpy = vi.fn((source: AskSource) => originalOpenAsk(source));
    useAppStore.setState({
      activeScene: 'shapes',
      menuOpen: false,
      askOpen: false,
      askSource: null,
      openAsk: openAskSpy,
    });
    useVisionStore.setState({ calibrating: false, mode: 'browser', status: 'running' });
    useTrackingStore.setState({ currentTracking: null, trackingHistory: [] });
    useInteractionStore.getState().resetPinchOccupancy();
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    useAppStore.setState({ openAsk: originalOpenAsk });
    document.body.innerHTML = '';
  });

  it('opens the ask bar once after a 700 ms empty-space pinch and not during the wait', () => {
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS - 1);
    expect(openAskSpy).not.toHaveBeenCalled();

    advance(1);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
    expect(openAskSpy).toHaveBeenCalledWith('gesture');
    expect(useAppStore.getState().askOpen).toBe(true);
    expect(useAppStore.getState().askSource).toBe('gesture');

    // Continued pinching after the bar opens cannot trigger again.
    setTracking(hand('pinch'));
    advance(5000);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
  });

  it('restarts the timer when the pinch releases before the threshold', () => {
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(400);
    setTracking(hand('none'));
    advance(200);
    setTracking(hand('pinch'));

    advance(ASK_HOLD_MS - 1);
    expect(openAskSpy).not.toHaveBeenCalled();
    advance(1);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
    expect(openAskSpy).toHaveBeenCalledWith('gesture');
  });

  it('does not open when the pinch starts on an occupied hand', () => {
    renderHook(() => usePinchHoldAsk());

    useInteractionStore.getState().setPinchOccupied('shapes', 'right', true);
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS * 2);
    expect(openAskSpy).not.toHaveBeenCalled();

    // Release, clear occupancy, and pinch empty space: now it fires.
    setTracking(hand('none'));
    useInteractionStore.getState().setPinchOccupied('shapes', 'right', false);
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
  });

  it('suppresses the pinch if occupancy turns on before the hold completes', () => {
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(300);
    useInteractionStore.getState().setPinchOccupied('shapes', 'right', true);
    advance(100);
    useInteractionStore.getState().setPinchOccupied('shapes', 'right', false);
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();

    setTracking(hand('none'));
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
  });

  it('does not open when the hand disappears mid-hold', () => {
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(300);
    setTracking(null);
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('does not open when the menu is open', () => {
    useAppStore.setState({ menuOpen: true });
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('does not open while calibration is active', () => {
    useVisionStore.setState({ calibrating: true });
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('does not open when the ask bar is already open', () => {
    useAppStore.setState({ askOpen: true, askSource: 'keyboard' });
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('does not open while an editable element has focus', () => {
    const input = document.createElement('input');
    document.body.appendChild(input);
    input.focus();
    expect(document.activeElement).toBe(input);

    renderHook(() => usePinchHoldAsk());
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('does not reopen a held pinch after the bar closes without a release frame', () => {
    const { unmount } = renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).toHaveBeenCalledTimes(1);

    act(() => {
      useAppStore.getState().closeAsk();
    });
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS * 2);
    expect(openAskSpy).toHaveBeenCalledTimes(1);

    setTracking(hand('none'));
    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).toHaveBeenCalledTimes(2);
    expect(openAskSpy).toHaveBeenLastCalledWith('gesture');

    unmount();
  });

  it('suppresses a hold when the menu opens and clears an active hold timer on unmount', () => {
    const { unmount } = renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(300);
    act(() => {
      useAppStore.getState().openMenu();
    });
    act(() => {
      useAppStore.getState().closeMenu();
    });
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();

    setTracking(hand('none'));
    setTracking(hand('pinch'));
    advance(300);
    unmount();
    advance(ASK_HOLD_MS);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it.each(['error', 'idle'] as const)(
    'cancels a pending hold when browser tracking goes to %s',
    (status) => {
      renderHook(() => usePinchHoldAsk());

      setTracking(hand('pinch'));
      advance(300);
      act(() => {
        useVisionStore.getState().setStatus(status);
      });
      advance(ASK_HOLD_MS);
      expect(openAskSpy).not.toHaveBeenCalled();

      // The same held pinch stays suppressed once tracking comes back.
      act(() => {
        useVisionStore.getState().setStatus('running');
      });
      setTracking(hand('pinch'));
      advance(ASK_HOLD_MS);
      expect(openAskSpy).not.toHaveBeenCalled();
    }
  );

  it('does not start a hold while browser tracking is unavailable', () => {
    useVisionStore.setState({ status: 'error' });
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS * 2);
    expect(openAskSpy).not.toHaveBeenCalled();
  });

  it('ignores browser tracker status in server mode', () => {
    useVisionStore.setState({ mode: 'server', status: 'idle' });
    renderHook(() => usePinchHoldAsk());

    setTracking(hand('pinch'));
    advance(ASK_HOLD_MS);
    expect(openAskSpy).toHaveBeenCalledTimes(1);
  });
});
