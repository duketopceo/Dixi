import { create } from 'zustand';

export type HandSide = 'left' | 'right';

interface InteractionStore {
  pinchOccupied: Record<HandSide, boolean>;
  setPinchOccupied: (side: HandSide, occupied: boolean) => void;
  resetPinchOccupancy: () => void;
}

const EMPTY_OCCUPANCY: Record<HandSide, boolean> = { left: false, right: false };

export const useInteractionStore = create<InteractionStore>((set) => ({
  pinchOccupied: { ...EMPTY_OCCUPANCY },
  setPinchOccupied: (side, occupied) =>
    set((state) => {
      if (state.pinchOccupied[side] === occupied) {
        return state;
      }
      return { pinchOccupied: { ...state.pinchOccupied, [side]: occupied } };
    }),
  resetPinchOccupancy: () => set({ pinchOccupied: { ...EMPTY_OCCUPANCY } }),
}));
