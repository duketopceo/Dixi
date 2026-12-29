import { render, act } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import DrawScene from '../DrawScene';
import { useTrackingStore, type TrackingData, type HandData } from '../../store/trackingStore';
import { useInteractionStore } from '../../store/interactionStore';

function hand(gesture: string, detected = true): HandData {
  return {
    detected,
    gesture,
    position: { x: 0.2, y: 0.3, z: 0 },
    confidence: 1,
    timestamp: Date.now(),
  };
}

function tracking(left: HandData | null, right: HandData | null): TrackingData {
  return { face: null, body: null, eyes: null, timestamp: Date.now(), hands: { left, right } };
}

function setTracking(data: TrackingData) {
  act(() => {
    useTrackingStore.getState().setTracking(data);
  });
}

describe('DrawScene occupancy', () => {
  beforeEach(() => {
    useTrackingStore.setState({ currentTracking: null, trackingHistory: [] });
    useInteractionStore.getState().resetPinchOccupancy();
    // Skip the paint loop; these tests only exercise occupancy publication.
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => undefined);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('marks a hand occupied while its pinch draws and clears on release, fist, or hand loss', () => {
    render(<DrawScene />);

    setTracking(tracking(null, hand('pinch')));
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: true });

    setTracking(tracking(hand('pinch'), hand('open_palm')));
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: true, right: false });

    setTracking(tracking(null, hand('closed_fist')));
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: false });

    setTracking(tracking(null, hand('pinch')));
    expect(useInteractionStore.getState().pinchOccupied.right).toBe(true);
    setTracking(tracking(null, null));
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: false });
  });

  it('clears occupancy on unmount', () => {
    const { unmount } = render(<DrawScene />);
    setTracking(tracking(hand('pinch'), hand('pinch')));
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: true, right: true });

    unmount();
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: false });
  });
});
