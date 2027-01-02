// A pinch dragging a selected 3D object keeps that hand busy, alongside the 2D
// scenes that can be mounted at the same time (server vision mode).

import { render, renderHook, act } from '@testing-library/react';
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import ProjectionScene from '../ProjectionScene';
import GestureShapes from '../GestureShapes';
import { usePinchHoldAsk } from '../../hooks/usePinchHoldAsk';
import { useAppStore } from '../../app/appStore';
import { useVisionStore } from '../../vision/visionStore';
import { useSceneStore } from '../../store/sceneStore';
import { useTrackingStore, type TrackingData, type HandData } from '../../store/trackingStore';
import { useInteractionStore } from '../../store/interactionStore';
import { ASK_HOLD_MS } from '../../vision/askPath';
import { createObject } from '../Scene/ObjectLibrary';

vi.mock('@react-three/fiber', () => {
  const three = { scene: { traverse: () => undefined, background: null }, camera: {} };
  return { useThree: () => three, useFrame: () => undefined };
});
vi.mock('../Scene/GestureCursor', () => ({ GestureCursor: () => null }));
vi.mock('../Scene/AIResponseText', () => ({ AIResponseText: () => null }));
vi.mock('../Scene/AIResponseCards', () => ({ AIResponseCards: () => null }));
vi.mock('../Scene/InteractiveObject', () => ({ InteractiveObject: () => null }));
vi.mock('../Scene/ParticleEffect', () => ({ ParticleBurst: () => null, ParticleRing: () => null }));
vi.mock('../Scene/GestureActionIndicator', () => ({ GestureActionIndicator: () => null }));
vi.mock('../Scene/GroupVisualization', () => ({ GroupVisualization: () => null }));

// Both scenes read the same hand: 3D wants [0,1], 2D maps [-1,1] onto the canvas.
const ON_2D_SQUARE = { x: 0, y: 0.1 };
const AWAY_FROM_2D_SHAPES = { x: 0.9, y: 0.9 };

function hand(gesture: string, position = AWAY_FROM_2D_SHAPES, detected = true): HandData {
  return { detected, gesture, position: { ...position, z: 0 }, confidence: 1, timestamp: Date.now() };
}

function setHands(left: HandData | null, right: HandData | null) {
  const data: TrackingData = {
    face: null, body: null, eyes: null, timestamp: Date.now(), hands: { left, right },
  };
  act(() => {
    useTrackingStore.getState().setTracking(data);
  });
}

function selectNewObject(): string {
  const object = createObject('box', [0, 0, -2]);
  act(() => {
    useSceneStore.getState().addObject(object);
    useSceneStore.getState().selectObject(object.id);
  });
  return object.id;
}

const occupied = () => useInteractionStore.getState().pinchOccupied;

describe('ProjectionScene pinch occupancy', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('requestAnimationFrame', () => 1);
    vi.stubGlobal('cancelAnimationFrame', () => undefined);
    // react-dom does not know the three.js element names; silence its warnings.
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    useAppStore.setState({ askOpen: false, askSource: null, menuOpen: false });
    useVisionStore.setState({ calibrating: false, mode: 'server' });
    useTrackingStore.setState({ currentTracking: null, trackingHistory: [] });
    useSceneStore.setState({ objects: [], selectedObjectId: null, selectedObjectIds: [] });
    useInteractionStore.getState().resetPinchOccupancy();
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('does not open the ask bar while a still pinch drags a selected 3D object', () => {
    renderHook(() => usePinchHoldAsk());
    render(<ProjectionScene />);
    selectNewObject();

    setHands(null, hand('pinch'));
    act(() => {
      vi.advanceTimersByTime(ASK_HOLD_MS * 2);
    });

    expect(useAppStore.getState().askOpen).toBe(false);
  });

  it('keeps a hand busy while either mounted scene still holds it', () => {
    const shapes = render(<GestureShapes />);
    render(<ProjectionScene />);
    selectNewObject();

    // The 2D scene holds nothing; it must not free the 3D drag.
    setHands(null, hand('pinch'));
    expect(occupied()).toEqual({ left: false, right: true });

    // Both hold it; the 3D scene lets go, then the other way round.
    setHands(null, hand('none'));
    setHands(null, hand('pinch', ON_2D_SQUARE));
    act(() => useSceneStore.getState().clearSelection());
    expect(occupied().right).toBe(true);

    selectNewObject();
    shapes.unmount();
    expect(occupied().right).toBe(true);
  });

  it('frees the hand when the 3D scene unmounts during a drag', () => {
    const scene = render(<ProjectionScene />);
    selectNewObject();
    setHands(null, hand('pinch'));
    expect(occupied().right).toBe(true);

    scene.unmount();
    expect(occupied()).toEqual({ left: false, right: false });
  });

  it('frees the hand when it is lost during a drag', () => {
    render(<ProjectionScene />);
    selectNewObject();

    for (const lost of [null, hand('pinch', AWAY_FROM_2D_SHAPES, false)]) {
      setHands(null, hand('pinch'));
      expect(occupied().right).toBe(true);
      setHands(null, lost);
      expect(occupied()).toEqual({ left: false, right: false });
    }
  });

  it('frees the hand when the drag is cancelled', () => {
    render(<ProjectionScene />);
    const first = selectNewObject();
    setHands(null, hand('pinch'));

    act(() => useSceneStore.getState().clearSelection());
    expect(occupied().right).toBe(false);

    act(() => useSceneStore.getState().selectObject(first));
    expect(occupied().right).toBe(true);
    act(() => useSceneStore.getState().removeObject(first));
    expect(occupied().right).toBe(false);
  });

  it('claims only the hand that drives the drag', () => {
    render(<ProjectionScene />);
    selectNewObject();

    setHands(hand('pinch'), null);
    expect(occupied()).toEqual({ left: true, right: false });

    // The right hand takes over the 3D scene when it appears.
    setHands(hand('pinch'), hand('pinch'));
    expect(occupied()).toEqual({ left: false, right: true });
  });
});
