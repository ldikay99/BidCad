import type { Camera3dInfo, Plan3d } from "@bidcad/protocol";
import { useEffect, useRef, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";

/** Free space around the plan, a share of its larger side. */
const MARGIN = 0.04;

function path(points: readonly number[]): string {
  const out: string[] = [];
  for (let i = 0; i + 1 < points.length; i += 2) out.push(`${points[i]},${-(points[i + 1] as number)}`);
  return out.join(" ");
}

/**
 * The storey one walks in as a small plan, with one's place and the way one looks. A click goes there at
 * once. The mark follows the camera by writing the SVG itself: walking renders nothing in React.
 */
export function WalkPlan() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [plan, setPlan] = useState<Plan3d | null>(null);
  const mark = useRef<SVGGElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const asked = useRef<{ x: number; y: number } | null>(null);
  const storey = useEngineState((s) => {
    const w = s.view3d?.walk;
    return `${w?.storey}/${w?.above}/${w?.below}/${s.view3d?.objects}`;
  });
  /** Changes when somebody comes near the edge of a plan that shows only a part of a large model. */
  const [round, setRound] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `storey` and `round` say when another plan is needed.
  useEffect(() => {
    let live = true;
    session.engine
      ?.ext("view3d.plan")
      .then((reply) => {
        if (live) setPlan(reply.value);
      })
      // One walks without it as well.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [session, storey, round]);

  const shown = plan !== null && plan.walls.length + plan.rooms.length > 0;
  useEffect(() => {
    if (!shown || plan === null) return undefined;
    const size = Math.max(plan.max[0] - plan.min[0], plan.max[1] - plan.min[1]);
    const place = ({ camera }: { camera: Camera3dInfo | null }) => {
      if (camera === null) return;
      const { eye, azimuth } = camera;
      mark.current?.setAttribute(
        "transform",
        `translate(${eye.x} ${-eye.y}) rotate(${(azimuth * 180) / Math.PI}) scale(${size / 100})`,
      );
      const out = eye.x < plan.min[0] || eye.x > plan.max[0] || eye.y < plan.min[1] || eye.y > plan.max[1];
      // Outside a small model there is no other plan: not again before one is somewhere else.
      const far =
        asked.current === null || Math.hypot(eye.x - asked.current.x, eye.y - asked.current.y) > size / 4;
      if (out && far) {
        asked.current = { x: eye.x, y: eye.y };
        setRound((n) => (n < 1000 ? n + 1 : 0));
      }
    };
    place(session.camera.getState());
    return session.camera.subscribe(place);
  }, [session, plan, shown]);

  if (!shown || plan === null) return null;
  const [w, h] = [plan.max[0] - plan.min[0], plan.max[1] - plan.min[1]];
  const free = Math.max(w, h) * MARGIN;
  const jump = (e: React.MouseEvent) => {
    const matrix = svg.current?.getScreenCTM();
    // Pressed with a key there is no place: the list of rooms is for that.
    if (!matrix || e.detail === 0) return;
    const at = new DOMPoint(e.clientX, e.clientY).matrixTransform(matrix.inverse());
    void view3dRequest(session, "view3d.walk", {
      on: true,
      to: { x: at.x, y: -at.y, z: plan.z },
      jump: true,
    });
  };
  return (
    <button
      type="button"
      aria-label={t("Plan: click to go there")}
      title={t("Plan: click to go there")}
      className="block w-full cursor-crosshair rounded-bc border border-field-border bg-field p-0"
      onClick={jump}
    >
      <svg
        ref={svg}
        aria-hidden="true"
        className="block h-32 w-full"
        viewBox={`${plan.min[0] - free} ${-plan.max[1] - free} ${w + free * 2} ${h + free * 2}`}
      >
        {plan.rooms.map((r) => (
          <polygon key={path(r.outline)} points={path(r.outline)} className="fill-control" />
        ))}
        {plan.stairs.map((r) => (
          <polygon
            key={path(r.outline)}
            points={path(r.outline)}
            className="fill-control-active stroke-text-dim"
            strokeWidth={1}
            vectorEffect="non-scaling-stroke"
          />
        ))}
        <path
          d={plan.walls.map(([x0, y0, x1, y1]) => `M${x0} ${-y0}L${x1} ${-y1}`).join("")}
          className="fill-none stroke-text"
          strokeWidth={2}
          strokeLinecap="square"
          vectorEffect="non-scaling-stroke"
        />
        <g ref={mark} data-testid="walk-plan-mark">
          <path d="M0 0L-9 -16A18 18 0 0 1 9 -16Z" className="fill-accent" fillOpacity={0.35} />
          <circle r={3.6} className="fill-accent stroke-field" strokeWidth={1} />
        </g>
      </svg>
    </button>
  );
}
