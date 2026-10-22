import type { ReactNode } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame, type DialogFrameProps } from "./DialogFrame.tsx";
import type { LoadState } from "./useEngineLoad.ts";

type FrameProps = Pick<DialogFrameProps, "title" | "description" | "size" | "bodyClassName" | "onClose">;

/**
 * Shows a dialog frame with a short message while the engine has not answered yet (or could not), and
 * the real dialog, built from the answer, once it has.
 */
export function Loaded<T>({
  state,
  frame,
  children,
}: {
  state: LoadState<T>;
  frame: FrameProps;
  children: (data: T) => ReactNode;
}) {
  const { t } = useI18n();
  if (state.status === "ready") return children(state.data);
  return (
    <DialogFrame {...frame} disabled showApply={false} onApply={async () => undefined}>
      {state.status === "loading" ? (
        <p role="status" className="text-text-dim">
          {t("Loading…")}
        </p>
      ) : (
        <p role="alert" className="text-danger">
          {state.message}
        </p>
      )}
    </DialogFrame>
  );
}
