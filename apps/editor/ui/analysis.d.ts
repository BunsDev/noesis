import type { AnalysisRequest, AnalysisResult, Evidence } from "@noesis/sdk";

export function createAnalysis(
  analyze: (request: AnalysisRequest) => Promise<AnalysisResult>,
): (source: string, loadDraft: (source: string, evidence: Evidence) => void) => void;
