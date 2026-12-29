import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useAppStore } from '../../app/appStore';
import { useInteractionStore } from '../interactionStore';

describe('ask state', () => {
  beforeEach(() => {
    useAppStore.setState({ askOpen: false, askSource: null, menuOpen: true, activeScene: 'shapes' });
    useInteractionStore.getState().resetPinchOccupancy();
  });

  it('opens the ask bar with a source, replaces source on reopen, and resets on close', () => {
    useAppStore.getState().openAsk('keyboard');
    expect(useAppStore.getState().askOpen).toBe(true);
    expect(useAppStore.getState().askSource).toBe('keyboard');

    useAppStore.getState().openAsk('gesture');
    expect(useAppStore.getState().askSource).toBe('gesture');

    useAppStore.getState().closeAsk();
    expect(useAppStore.getState().askOpen).toBe(false);
    expect(useAppStore.getState().askSource).toBeNull();
  });
});

describe('interaction occupancy state', () => {
  beforeEach(() => {
    useInteractionStore.getState().resetPinchOccupancy();
  });

  it('tracks occupancy per hand independently', () => {
    useInteractionStore.getState().setPinchOccupied('left', true);
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: true, right: false });

    useInteractionStore.getState().setPinchOccupied('left', false);
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: false });

    useInteractionStore.getState().setPinchOccupied('right', true);
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: true });
  });

  it('resets both hands', () => {
    useInteractionStore.getState().setPinchOccupied('left', true);
    useInteractionStore.getState().setPinchOccupied('right', true);

    useInteractionStore.getState().resetPinchOccupancy();
    expect(useInteractionStore.getState().pinchOccupied).toEqual({ left: false, right: false });
  });

  it('does not notify subscribers when an occupancy update is unchanged', () => {
    const listener = vi.fn();
    const unsubscribe = useInteractionStore.subscribe(listener);

    useInteractionStore.getState().setPinchOccupied('left', false);
    expect(listener).not.toHaveBeenCalled();

    useInteractionStore.getState().setPinchOccupied('left', true);
    expect(listener).toHaveBeenCalledTimes(1);

    useInteractionStore.getState().setPinchOccupied('left', true);
    expect(listener).toHaveBeenCalledTimes(1);

    unsubscribe();
  });
});
