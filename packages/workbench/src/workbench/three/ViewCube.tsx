import type { Camera3dInfo } from "@bidcad/protocol";
import type { KeyboardEvent, PointerEvent } from "react";
import { useEffect, useId, useRef } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import {
  type Basis,
  DEFAULT_BASIS,
  FACES,
  type FaceName,
  PATCHES,
  project,
  turnTo,
  visible,
} from "./cube.ts";

/** Radians of orbit per pixel dragged on the cube, and per arrow key. */
const DRAG_STEP = 0.012;
const KEY_STEP = Math.PI / 12;
/** A press that moved less than this is a click. */
const CLICK_SLOP = 4;

/** `azimuth,elevation,distance,x,y,z` (degrees and drawing units; the point looked at). */
function cameraText({ azimuth, elevation, distance, target }: Camera3dInfo): string {
  const degrees = (a: number) => (a * 180) / Math.PI;
  return [degrees(azimuth), degrees(elevation), distance, target.x, target.y, target.z]
    .map((v) => String(Math.round(v * 1000) / 1000))
    .join(",");
}

/**
 * The view cube: click a face, an edge or a corner to look from there, drag to orbit. It follows the
 * camera by writing the SVG itself, so orbiting renders nothing in React.
 */
export function ViewCube() {
  const { t } = useI18n();
  const session = useEngineSession();
  const patches = useRef<(SVGPolygonElement | null)[]>([]);
  const labels = useRef<(SVGTextElement | null)[]>([]);
  const drag = useRef<{
    x: number;
    y: number;
    moved: boolean;
    dx: number;
    dy: number;
    frame: number | null;
  } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const hintId = useId();
  const names: Record<FaceName, string> = {
    top: t("Top"),
    bottom: t("Bottom"),
    front: t("Front"),
    back: t("Back"),
    left: t("Left"),
    right: t("Right"),
  };

  useEffect(() => {
    const draw = (basis: Basis) => {
      PATCHES.forEach((patch, i) => {
        const node = patches.current[i];
        if (!node) return;
        const seen = visible(patch.face, basis);
        node.style.display = seen ? "" : "none";
        if (seen)
          node.setAttribute("points", patch.corners.map((c) => project(c, basis).join(",")).join(" "));
      });
      FACES.forEach((face, i) => {
        const node = labels.current[i];
        if (!node) return;
        const seen = visible(face, basis);
        node.style.display = seen ? "" : "none";
        if (seen) {
          const [x, y] = project(face.normal, basis);
          node.setAttribute("x", String(x));
          node.setAttribute("y", String(y));
        }
      });
    };
    const follow = (camera: Camera3dInfo | null) => {
      draw(camera ?? DEFAULT_BASIS);
      // Where the camera is, as the plan's overlays say what they show (`data-view`).
      if (camera !== null) root.current?.setAttribute("data-camera", cameraText(camera));
    };
    follow(session.camera.getState().camera);
    return session.camera.subscribe((s) => follow(s.camera));
  }, [session]);

  useEffect(
    () => () => {
      if (drag.current?.frame != null) cancelAnimationFrame(drag.current.frame);
    },
    [],
  );

  const orbit = (right: number, up: number) => void view3dRequest(session, "view3d.orbit", { right, up });

  const handleDown = (event: PointerEvent<SVGSVGElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, y: event.clientY, moved: false, dx: 0, dy: 0, frame: null };
  };
  const handleMove = (event: PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    if (d === null) return;
    const [dx, dy] = [event.clientX - d.x, event.clientY - d.y];
    if (!d.moved && Math.hypot(dx, dy) < CLICK_SLOP) return;
    d.moved = true;
    d.x = event.clientX;
    d.y = event.clientY;
    d.dx += dx;
    d.dy += dy;
    d.frame ??= requestAnimationFrame(() => {
      d.frame = null;
      const [x, y] = [d.dx, d.dy];
      d.dx = 0;
      d.dy = 0;
      orbit(-x * DRAG_STEP, y * DRAG_STEP);
    });
  };
  const handleUp = (event: PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    drag.current = null;
    if (d === null || d.moved) return;
    const hit = document.elementFromPoint(event.clientX, event.clientY);
    const index = hit?.getAttribute("data-patch");
    const patch = index == null ? undefined : PATCHES[Number(index)];
    if (patch) void view3dRequest(session, "view3d.turn", { ...turnTo(patch.direction), smooth: true });
  };
  const handleKey = (event: KeyboardEvent<HTMLDivElement>) => {
    const step: Record<string, [number, number]> = {
      ArrowLeft: [KEY_STEP, 0],
      ArrowRight: [-KEY_STEP, 0],
      ArrowUp: [0, -KEY_STEP],
      ArrowDown: [0, KEY_STEP],
    };
    const move = step[event.key];
    if (move === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    orbit(move[0], move[1]);
  };

  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset cannot hold the keyboard handler of the cube.
    <div
      ref={root}
      role="group"
      // biome-ignore lint/a11y/noNoninteractiveTabindex: the cube is operated with the arrow keys.
      tabIndex={0}
      aria-label={t("View cube")}
      aria-describedby={hintId}
      data-testid="view-cube"
      className="pointer-events-auto size-24 shrink-0 cursor-pointer touch-none rounded-bc select-none sm:size-28"
      onKeyDown={handleKey}
    >
      <span id={hintId} hidden>
        {t("Arrow keys turn the view. The view buttons below look from the top, a side or a corner.")}
      </span>
      <svg
        viewBox="0 0 100 100"
        className="size-full drop-shadow"
        aria-hidden="true"
        onPointerDown={handleDown}
        onPointerMove={handleMove}
        onPointerUp={handleUp}
        onPointerCancel={() => {
          drag.current = null;
        }}
      >
        {PATCHES.map((patch, i) => (
          <polygon
            key={`${patch.face.name}${patch.direction.join("")}`}
            ref={(node) => {
              patches.current[i] = node;
            }}
            data-patch={i}
            data-direction={patch.direction.join(",")}
            data-face={patch.face.name}
            className="fill-chrome-alt stroke-field-border stroke-[0.4] hover:fill-accent"
          />
        ))}
        {FACES.map((face, i) => (
          <text
            key={face.name}
            ref={(node) => {
              labels.current[i] = node;
            }}
            textAnchor="middle"
            dominantBaseline="central"
            className="pointer-events-none fill-text text-[9px] font-semibold"
          >
            {names[face.name]}
          </text>
        ))}
      </svg>
    </div>
  );
}
