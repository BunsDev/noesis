import type { AnalysisRequest, AnalysisResult, AnalysisWitness, Evidence } from "@noesis/sdk";

export function createAnalysis(
  analyze: (request: AnalysisRequest) => Promise<AnalysisResult>,
  capture: (request: AnalysisRequest, witness: AnalysisWitness) => void,
): (source: string, loadDraft: (source: string, evidence: Evidence) => void) => void;
