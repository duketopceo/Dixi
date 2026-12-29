import { create } from 'zustand';

export type SceneId = 'shapes' | 'draw';
export type AskSource = 'keyboard' | 'gesture';

interface AppStore {
  activeScene: SceneId | null;
  menuOpen: boolean;
  setScene: (id: SceneId | null) => void;
  openMenu: () => void;
  closeMenu: () => void;
  toggleMenu: () => void;
  askOpen: boolean;
  askSource: AskSource | null;
  openAsk: (source: AskSource) => void;
  closeAsk: () => void;
}

export const useAppStore = create<AppStore>((set, get) => ({
  activeScene: 'shapes',
  menuOpen: true, // start at the launcher
  setScene: (id) => set({ activeScene: id, menuOpen: false }),
  openMenu: () => set({ menuOpen: true }),
  closeMenu: () => set({ menuOpen: false }),
  toggleMenu: () => set({ menuOpen: !get().menuOpen }),
  askOpen: false,
  askSource: null,
  openAsk: (source) => set({ askOpen: true, askSource: source }),
  closeAsk: () => set({ askOpen: false, askSource: null }),
}));
