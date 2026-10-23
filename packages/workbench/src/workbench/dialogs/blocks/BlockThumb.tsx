import { cx, Icon } from "@bidcad/ui-kit";
import { useState } from "react";
import type { BlockEntry } from "./model.ts";

/**
 * A block's picture: the image the engine renders of it when `blocks.list` gives one (a PNG or SVG data
 * URL), else a generic block icon (also when the image cannot be shown).
 */
export function BlockThumb({
  block,
  size = 28,
  className,
}: {
  block: BlockEntry;
  size?: number;
  className?: string;
}) {
  const [failed, setFailed] = useState(false);
  return (
    <span
      style={{ width: size, height: size }}
      className={cx(
        "flex shrink-0 items-center justify-center overflow-hidden rounded-sm bg-canvas text-text-dim",
        className,
      )}
    >
      {block.preview === null || failed ? (
        <Icon name="blocks-panel" size={Math.round(size * 0.6)} />
      ) : (
        <img
          src={block.preview}
          alt=""
          width={size}
          height={size}
          className="size-full object-contain"
          onError={() => setFailed(true)}
        />
      )}
    </span>
  );
}
