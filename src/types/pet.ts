export type PetMode = "study" | "idle" | "listening" | "speaking";

export type PetEmotion = "happy" | "neutral" | "sad" | "excited" | "sleepy";

export interface Position {
  x: number;
  y: number;
}

export interface Live2DState {
  modelIndex: number;
  isLoaded: boolean;
}

export interface PetState {
  mode: PetMode;
  emotion: PetEmotion;
  position: Position;
  live2d: Live2DState;
}

export interface PerformanceMetrics {
  cpu: number;
  memory: number;
  fps: number;
}

export const PERFORMANCE_LIMITS = {
  idleCpu: 5,
  peakCpu: 35,
  idleMemory: 400,
  studyMemory: 800,
} as const;
