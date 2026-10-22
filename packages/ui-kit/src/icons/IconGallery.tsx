import type { CSSProperties } from "react";
import { ICON_GROUPS, ICONS, type IconName } from "./registry.ts";

export interface IconGalleryProps {
  /** Pixel sizes each icon is drawn at. Defaults to the two production sizes. */
  sizes?: readonly number[];
}

const gridStyle: CSSProperties = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fill, minmax(168px, 1fr))",
  gap: 4,
  margin: 0,
  padding: 0,
  listStyle: "none",
};

const cellStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 8,
  padding: "6px 8px",
  background: "var(--bc-panel)",
  border: "1px solid var(--bc-panel-border)",
  borderRadius: "var(--bc-radius)",
  color: "var(--bc-text)",
};

const labelStyle: CSSProperties = {
  color: "var(--bc-text-dim)",
  font: "var(--bc-font-size-xs) var(--bc-font-ui)",
  overflowWrap: "anywhere",
};

/**
 * Renders every icon in the set at each size, grouped like the command catalogue. It is a test and
 * review aid: nothing in the product renders it.
 */
export function IconGallery({ sizes = [16, 24] }: IconGalleryProps) {
  return (
    <div data-testid="icon-gallery" style={{ padding: 12, background: "var(--bc-chrome)" }}>
      {Object.entries(ICON_GROUPS).map(([group, names]) => (
        <section key={group} aria-label={group} style={{ marginBottom: 12 }}>
          <h2
            style={{
              margin: "0 0 6px",
              color: "var(--bc-text)",
              font: "600 var(--bc-font-size-lg) var(--bc-font-ui)",
            }}
          >
            {group}
          </h2>
          <ul style={gridStyle}>
            {(names as readonly IconName[]).map((name) => {
              const Glyph = ICONS[name];
              return (
                <li key={name} data-icon={name} style={cellStyle}>
                  {sizes.map((size) => (
                    <Glyph key={size} size={size} />
                  ))}
                  <span style={labelStyle}>{name}</span>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
