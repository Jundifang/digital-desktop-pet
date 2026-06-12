import { createContext, useContext, useReducer, ReactNode } from "react";
import { PetMode, PetEmotion, PetState, Position, Live2DState } from "../types/pet";

type PetAction =
  | { type: "SET_MODE"; payload: PetMode }
  | { type: "SET_EMOTION"; payload: PetEmotion }
  | { type: "SET_POSITION"; payload: Position }
  | { type: "SET_LIVE2D_MODEL"; payload: number }
  | { type: "SET_LIVE2D_LOADED"; payload: boolean };

interface PetContextType {
  state: PetState;
  dispatch: React.Dispatch<PetAction>;
}

const initialLive2DState: Live2DState = {
  modelIndex: 0,
  isLoaded: false,
};

const initialState: PetState = {
  mode: "idle",
  emotion: "neutral",
  position: { x: 100, y: 100 },
  live2d: initialLive2DState,
};

function petReducer(state: PetState, action: PetAction): PetState {
  switch (action.type) {
    case "SET_MODE":
      return { ...state, mode: action.payload };
    case "SET_EMOTION":
      return { ...state, emotion: action.payload };
    case "SET_POSITION":
      return { ...state, position: action.payload };
    case "SET_LIVE2D_MODEL":
      return { ...state, live2d: { ...state.live2d, modelIndex: action.payload } };
    case "SET_LIVE2D_LOADED":
      return { ...state, live2d: { ...state.live2d, isLoaded: action.payload } };
    default:
      return state;
  }
}

const PetContext = createContext<PetContextType | undefined>(undefined);

export function PetProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(petReducer, initialState);

  return (
    <PetContext.Provider value={{ state, dispatch }}>
      {children}
    </PetContext.Provider>
  );
}

export function usePet() {
  const context = useContext(PetContext);
  if (!context) {
    throw new Error("usePet must be used within PetProvider");
  }
  return context;
}
