/**
 * The sample drawings: three real drawings made by BidCad itself (`tools/samples`), served as static files
 * from `samples/` next to the page. Nothing of a sample is fetched until the person opens it; the preview
 * pictures are small and load lazily.
 */

export interface SampleInfo {
  /** The file stem: `samples/<id>.dxf` and `samples/<id>.webp`. */
  id: "residential-building" | "mechanical-assembly" | "subdivision-site-plan";
  /** The title of the drawing's tab (English; the file name when saved). */
  fileName: string;
}

/** The samples in the order they are listed. Names and descriptions are translated where they are shown. */
export const SAMPLES: readonly SampleInfo[] = [
  { id: "residential-building", fileName: "Residential building.dxf" },
  { id: "mechanical-assembly", fileName: "Mechanical assembly.dxf" },
  { id: "subdivision-site-plan", fileName: "Subdivision site plan.dxf" },
];

/** Where the sample files are served, relative to the page (the standalone app serves them at `/samples/`). */
export const SAMPLES_PATH = "samples/";

function resolve(file: string): string {
  return new URL(`${SAMPLES_PATH}${file}`, document.baseURI).href;
}

export function sampleDrawingUrl(id: SampleInfo["id"]): string {
  return resolve(`${id}.dxf`);
}

export function samplePreviewUrl(id: SampleInfo["id"]): string {
  return resolve(`${id}.webp`);
}
