/*
 * The plan symbol of a library component, drawn from its footprint until a rendered picture of it exists.
 * Width runs across, depth down; the back of the component is at the top.
 */

export function PlanSymbol({ id, width, depth }: { id: string; width: number; depth: number }) {
  const scale = 34 / Math.max(width, depth, 1e-6);
  const w = Math.max(6, width * scale);
  const d = Math.max(6, depth * scale);
  const x = 20 - w / 2;
  const y = 20 - d / 2;
  const kind = id.split(".")[0];
  const round =
    id === "table.round" ||
    [
      "tree",
      "shrub",
      "vase",
      "grass",
      "umbrella",
      "lamp",
      "diffuser",
      "fan",
      "smoke",
      "bollard",
      "hydrant",
    ].includes(kind ?? "");
  return (
    <svg viewBox="0 0 40 40" className="size-12 text-text-dim" aria-hidden="true">
      <g fill="none" stroke="currentColor" strokeWidth={1.2} strokeLinejoin="round">
        {round ? (
          <>
            <circle cx={20} cy={20} r={Math.min(w, d) / 2} />
            <path
              d={`M20 ${20 - Math.min(w, d) / 2}v${Math.min(w, d)}M${20 - Math.min(w, d) / 2} 20h${Math.min(w, d)}`}
            />
          </>
        ) : (
          <>
            <rect x={x} y={y} width={w} height={d} rx={1.5} />
            {kind === "bed" || kind === "crib" ? (
              <path
                d={`M${x} ${y + d * 0.28}h${w}M${x + w * 0.12} ${y + d * 0.08}h${w * 0.3}v${d * 0.13}h${-w * 0.3}z`}
              />
            ) : kind === "sofa" || kind === "armchair" || kind === "lounger" || kind === "chair" ? (
              <path
                d={`M${x} ${y + d * 0.25}h${w}M${x + w * 0.12} ${y + d * 0.25}v${d * 0.75}M${x + w * 0.88} ${y + d * 0.25}v${d * 0.75}`}
              />
            ) : kind === "toilet" || kind === "bidet" ? (
              <ellipse cx={20} cy={y + d * 0.62} rx={w * 0.35} ry={d * 0.3} />
            ) : kind === "basin" ||
              kind === "vanity" ||
              kind === "kitchen" ||
              kind === "bathtub" ||
              kind === "shower" ? (
              <rect
                x={x + w * 0.1}
                y={y + d * 0.18}
                width={w * 0.8}
                height={d * 0.68}
                rx={Math.min(w, d) * 0.2}
              />
            ) : (
              <path d={`M${x} ${y}l${w} ${d}M${x + w} ${y}l${-w} ${d}`} strokeOpacity={0.45} />
            )}
          </>
        )}
      </g>
    </svg>
  );
}
