import type { AnalysisRequest, AnalysisWitness } from "@noesis/sdk";

export function createProjects(
  call: (operation: string, input?: unknown, signal?: AbortSignal) => Promise<unknown>,
  download?: (body: string, filename: string) => void,
): {
  open: (source?: string) => void;
  capture: (request: AnalysisRequest, witness: AnalysisWitness) => void;
};
