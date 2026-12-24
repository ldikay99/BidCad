// Where the PDF import shows in the workbench. Its window and its report are chunks of their own: nothing of
// them is in the first bundle.
import { lazy, Suspense } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { pdfStore } from "./open.ts";

const PdfWindow = lazy(() => import("./PdfWindow.tsx"));
const PdfReport = lazy(() => import("./PdfReport.tsx"));

export function PdfHost() {
  const session = useEngineSession();
  const job = useStore(pdfStore(session), (s) => s.job);
  const report = useStore(pdfStore(session), (s) => s.report);
  return (
    <>
      {job === null ? null : (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <PdfWindow key={job.id} job={job} />
          </Suspense>
        </ErrorBoundary>
      )}
      {report === null ? null : (
        <ErrorBoundary>
          <Suspense fallback={null}>
            <PdfReport key={report.id} report={report.result} />
          </Suspense>
        </ErrorBoundary>
      )}
    </>
  );
}
