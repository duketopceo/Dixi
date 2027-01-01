import { create } from 'zustand';

export type HandSide = 'left' | 'right';

/** A scene that can use a pinch. Scenes can be mounted at the same time. */
export type PinchOwner = 'shapes' | 'draw' | 'scene3d';

type Occupancy = Record<HandSide, boolean>;
type Claims = Partial<Record<PinchOwner, Occupancy>>;

interface InteractionStore {
  claims: Claims;
  /** A hand is occupied while any scene claims it. */
  pinchOccupied: Occupancy;
  setPinchOccupied: (owner: PinchOwner, side: HandSide, occupied: boolean) => void;
  /** Drop one scene's claims, leaving the others in place. */
  releasePinchOccupancy: (owner: PinchOwner) => void;
  /** Drop every claim. */
  resetPinchOccupancy: () => void;
}

const EMPTY_OCCUPANCY: Occupancy = { left: false, right: false };

function withClaims(claims: Claims) {
  const all = Object.values(claims);
  return {
    claims,
    pinchOccupied: {
      left: all.some((claim) => claim.left),
      right: all.some((claim) => claim.right),
    },
  };
}

export const useInteractionStore = create<InteractionStore>((set) => ({
  claims: {},
  pinchOccupied: { ...EMPTY_OCCUPANCY },
  setPinchOccupied: (owner, side, occupied) =>
    set((state) => {
      const claim = state.claims[owner] ?? EMPTY_OCCUPANCY;
      if (claim[side] === occupied) {
        return state;
      }
      return withClaims({ ...state.claims, [owner]: { ...claim, [side]: occupied } });
    }),
  releasePinchOccupancy: (owner) =>
    set((state) => {
      if (!state.claims[owner]) {
        return state;
      }
      const rest = { ...state.claims };
      delete rest[owner];
      return withClaims(rest);
    }),
  resetPinchOccupancy: () => set(withClaims({})),
}));
