/** Drawing file formats the host can exchange with the workbench. */
export type DrawingFormat = "dxf" | "dwg";

/** A drawing file crossing the host boundary. */
export interface HostDrawing {
  bytes: ArrayBuffer;
  /** File name including the extension. */
  name: string;
  format: DrawingFormat;
}

/** Who is working, where, and what they may do. Always issued by the host, never by the browser. */
export interface HostContext {
  tenantId: string;
  projectId: string;
  userId: string;
  displayName: string;
  permissions: string[];
}

/**
 * Everything the embedding product provides to the workbench. BidCad has no accounts of its own:
 * identity, tenancy, permissions and file storage come through this bridge.
 */
export interface HostBridge {
  getContext(): Promise<HostContext>;
  /** The drawing to open, or `null` to start empty. */
  loadDrawing(): Promise<HostDrawing | null>;
  /** Stores a new version of the drawing and returns its id. */
  saveDrawing(drawing: HostDrawing): Promise<{ versionId: string }>;
  /** Fetches a file referenced by the drawing (external references, fonts); `null` when unknown. */
  resolveAsset?(path: string): Promise<ArrayBuffer | null>;
  onDirtyChange?(dirty: boolean): void;
  /** Handles (entity ids) of the selected objects. */
  onSelectionChange?(handles: string[]): void;
  /** Called with the id of every command the person starts. */
  onCommand?(id: string): void;
  /** Base URL of the BidCad API as the host proxies it (same origin); relative URLs when absent. */
  apiBase?: string;
}
