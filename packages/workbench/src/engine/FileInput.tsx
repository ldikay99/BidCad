import { useEffect, useRef } from "react";
import { useI18n } from "../i18n/index.ts";
import { useFileActions } from "./EngineProvider.tsx";

/**
 * The `<input type="file">` behind File > Open where the browser has no file picker API (and the one
 * tests drive). Hidden; it is never focused by the person.
 */
export function FileInput() {
  const { t } = useI18n();
  const files = useFileActions();
  const ref = useRef<HTMLInputElement>(null);

  useEffect(() => {
    files.fileInput = ref.current;
    files.downloadParent = ref.current?.parentElement ?? null;
    return () => {
      files.fileInput = null;
      files.downloadParent = null;
    };
  }, [files]);

  return (
    <input
      ref={ref}
      type="file"
      hidden
      multiple
      accept=".dxf,.dwg,.pdf"
      tabIndex={-1}
      aria-label={t("Open drawing file")}
      data-testid="file-input"
      onChange={(event) => {
        const input = event.currentTarget;
        const chosen = input.files ? [...input.files] : [];
        input.value = "";
        void files.openFiles(chosen);
      }}
    />
  );
}
