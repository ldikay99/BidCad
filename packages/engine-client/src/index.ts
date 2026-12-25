// The main thread's only door to the engine: the worker client, its errors, the journal and the
// browser fonts. Protocol types come from @bidcad/protocol (generated from Rust).

export type * from "@bidcad/protocol";
export { EXT_METHODS, PROTOCOL_VERSION, RESULT_KINDS } from "@bidcad/protocol";
export { type WorkInfo, type WorkKind, workDone, workUnderWay } from "./activity.ts";
export {
  CARD_IDLE_MS,
  CardShelf,
  type PictureJob,
  type PictureOptions,
  type RenderDevice,
  renderPicture,
} from "./card/render.ts";
export {
  CardCancelled,
  type CardPicture,
  CardRefused,
  CardStage,
  type CardStageOptions,
  type CardTask,
  CardUnavailable,
} from "./card/stage.ts";
export {
  type CallArgs,
  type CallOptions,
  type CanvasOptions,
  type CrashEvent,
  createEngine,
  type DeliverEvent,
  type EngineApi,
  EngineClient,
  type EngineOptions,
  type ExtCallArgs,
  type ExtParamsOf,
  type ExtReply,
  type ParamsOf,
  type RecoveredEvent,
  type RegisterFontOptions,
  type Reply,
} from "./client.ts";
export { Darkroom, type DarkroomOptions } from "./darkroom/darkroom.ts";
export type { FileFormat, FileOptions } from "./darkroom/messages.ts";
export {
  type CrashReason,
  EngineCrashed,
  EngineError,
  ExportError,
  type ExportErrorCode,
  ProtocolMismatch,
  RequestAborted,
} from "./errors.ts";
// Exports run through `EngineClient.exportDrawing`; the exporter's helpers (`exportCommand`, …) are in
// `exporter.ts` for tests and tools that import it directly.
export type {
  ExportArea,
  ExportCommand,
  ExporterOptions,
  ExportFont,
  ExportFormat,
  ExportOptions,
  ExportPhase,
  ExportPoint,
  ExportProgress,
  ExportResult,
  ExportSource,
  PrintOptions,
  PrintPaper,
  PrintResult,
  PrintSource,
} from "./export.ts";
// Printing: `printDrawing(engine, options)` makes a print-ready PDF in the export worker and returns it
// with the paper it is sized to.
export { printDrawing } from "./exporter.ts";
// 3D files and realistic renders are functions of their own (not methods), so only what uses them loads them.
export {
  canChooseFolder,
  chooseFolder,
  downloadFiles,
  type Export3dFormat,
  type Export3dOptions,
  type Export3dResult,
  export3d,
  type Folder,
  type Import3dOptions,
  type ImportFile,
  import3d,
  type NamedFile,
  packFiles,
  saveToFolder,
} from "./files3d.ts";
export {
  BUNDLED_FONTS,
  chooseFont,
  type FaceKind,
  type FontChoice,
  type FontEngine,
  type FontFace,
  type FontFamily,
  FontLoader,
  type FontLoaderOptions,
  type FontManifest,
  type FontScript,
  faceAliases,
  fallbackFont,
  fontFamilies,
  fontNameKey,
  isStrokeFont,
  type LocalFont,
  localFontsAvailable,
  queryLocalFonts,
  registerLocalFont,
} from "./fonts.ts";
export { claimInstance, defaultInstanceBase, type InstanceClaim, MAX_INSTANCES } from "./instance.ts";
export {
  type EnvEntry,
  foldEnv,
  indexedDbJournal,
  isEnvEntry,
  type Journal,
  type JournalContents,
  type JournalEntry,
  type JournalRecord,
  type JournalSnapshot,
  type JournalSnapshotDoc,
  journalDatabaseName,
  memoryJournal,
  requestPersistentStorage,
  vfsKey,
} from "./journal.ts";
export { LiveRender, type LiveRenderOptions, type LiveRenderState } from "./live/render.ts";
export { localFontPermission, looseFontName, mapLocalFonts, matchLocalFont } from "./localFonts.ts";
export { type MaterialPictureRequest, MaterialPictures } from "./materialPicture.ts";
// PDF plans: a function of its own too, so only who opens one loads the reader.
export {
  openPdf,
  type PdfConvertOptions,
  type PdfConvertRequest,
  PdfError,
  type PdfErrorCode,
  type PdfOpenOptions,
  type PdfPixels,
  type PdfPlaceOptions,
  PdfReader,
  type PdfRequestOptions,
  placePdfPlan,
} from "./pdf/reader.ts";
export { withDpi } from "./png.ts";
export {
  defaultRenderWorkers,
  inOnePiece,
  type ProcessorJob,
  Render3dError,
  type Render3dErrorCode,
  type Render3dOptions,
  type Render3dPreview,
  type Render3dProgress,
  type Render3dResult,
  type Render3dState,
  type RenderJob,
  type RenderSource,
  render3d,
  renderSize,
} from "./render3d.ts";
export { estimateRender3d, type RenderEstimate, type RenderEstimateOptions } from "./renderSpeed.ts";
export { type BootPhase, type StartupPhase, type StartupStatus, StartupTracker } from "./startup.ts";
export {
  detectFontKind,
  type FontFileInput,
  type FontFileKind,
  indexedDbUserFonts,
  isFontFileName,
  MAX_USER_FONT_BYTES,
  MAX_USER_FONT_LIBRARY_BYTES,
  MAX_USER_FONTS,
  memoryUserFonts,
  splitFontFiles,
  type UserFont,
  type UserFontEngine,
  UserFontError,
  UserFontLibrary,
  type UserFontRefusal,
  type UserFontStore,
  userFontKey,
  userFontLibrary,
} from "./userFonts.ts";
// Videos of a tour: a function of their own too, for the same reason.
export { type Container, chooseEncoding, type Encoding, type VideoQuality } from "./video/codecs.ts";
export type { VideoParts, VideoSpent } from "./video/messages.ts";
export { stepOptions, VIDEO_STEPS, type VideoStep } from "./video/steps.ts";
export {
  measureVideo,
  renderVideo,
  type VideoCost,
  VideoError,
  type VideoErrorCode,
  type VideoJob,
  type VideoOptions,
  type VideoPicture,
  type VideoProgress,
  type VideoResult,
  type VideoState,
} from "./video/video.ts";
export { type ZipEntry, zipFiles } from "./zip.ts";
