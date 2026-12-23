import { defineIcon } from "./core.tsx";
import { head } from "./geometry.ts";

/*
 * 3D glyphs: solids, building elements, lights, cameras, materials and the tools of the 3D view.
 * Solids are drawn isometrically (top face light, edges stroked), building elements as the front
 * view a person recognises.
 */

const CUBE = "M12 3.75L19.5 8v8.25l-7.5 4-7.5-4V8z";
const CUBE_EDGES = "M4.5 8l7.5 4.25L19.5 8M12 12.25v8";

export const CubeIcon = defineIcon("CubeIcon", [
  ["p", CUBE],
  ["p", CUBE_EDGES],
]);

export const BoxSolidIcon = defineIcon("BoxSolidIcon", [
  ["a", "M12 3.75L19.5 8 12 12.25 4.5 8z"],
  ["p", CUBE],
  ["p", CUBE_EDGES],
]);

export const WedgeSolidIcon = defineIcon("WedgeSolidIcon", [
  ["p", "M3.75 19.5h12L3.75 8.25z"],
  ["p", "M3.75 8.25l4.5-3 12 11.25-4.5 3"],
]);

export const CylinderSolidIcon = defineIcon("CylinderSolidIcon", [
  ["p", "M5.25 6.75v10.5c0 1.66 3 3 6.75 3s6.75-1.34 6.75-3V6.75"],
  ["a", "M5.25 6.75c0-1.66 3-3 6.75-3s6.75 1.34 6.75 3-3 3-6.75 3-6.75-1.34-6.75-3z"],
]);

export const ConeSolidIcon = defineIcon("ConeSolidIcon", [
  ["p", "M5.25 17.25L12 3.75l6.75 13.5"],
  ["p", "M5.25 17.25c0 1.66 3 3 6.75 3s6.75-1.34 6.75-3"],
  ["s", "M5.25 17.25c0-1.66 3-3 6.75-3s6.75 1.34 6.75 3"],
]);

export const PyramidSolidIcon = defineIcon("PyramidSolidIcon", [
  ["p", "M12 3.75L3.75 17.25 12 20.25l8.25-3z"],
  ["p", "M12 3.75v16.5"],
  ["s", "M3.75 17.25l8.25-3 8.25 3M12 3.75v10.5"],
]);

export const SphereSolidIcon = defineIcon("SphereSolidIcon", [
  ["c", 12, 12, 8.25],
  ["p", "M3.75 12c0 1.8 3.7 3.25 8.25 3.25s8.25-1.45 8.25-3.25"],
  ["s", "M3.75 12c0-1.8 3.7-3.25 8.25-3.25s8.25 1.45 8.25 3.25"],
]);

export const TorusSolidIcon = defineIcon("TorusSolidIcon", [
  ["p", "M3.75 12c0-3.3 3.7-6 8.25-6s8.25 2.7 8.25 6-3.7 6-8.25 6-8.25-2.7-8.25-6z"],
  ["p", "M8.25 11.25c.6 1.2 2 2 3.75 2s3.15-.8 3.75-2M9.3 12.45c.6-.8 1.6-1.2 2.7-1.2s2.1.4 2.7 1.2"],
]);

/** Two tiers of storeys with their windows. */
export const TowerIcon = defineIcon("TowerIcon", [
  ["p", "M4.5 20.25V9.75h15v10.5zM7.5 9.75v-6h9v6"],
  ["s", "M10.5 6v1.5M13.5 6v1.5M7.5 12v1.5M10.5 12v1.5M13.5 12v1.5M16.5 12v1.5M7.5 16.5V18M16.5 16.5V18"],
  ["p", "M10.5 20.25v-3.75h3v3.75"],
]);

/** A capital A with its thickness behind. */
export const TextSolidIcon = defineIcon("TextSolidIcon", [
  ["p", "M3.75 20.25l5.25-13.5h1.5l5.25 13.5h-2.25l-1.5-4.125H7.5L6 20.25z"],
  ["p", "M8.25 13.875h3L9.75 9.75z"],
  ["s", "M9 6.75l3.75-3h1.5l-3.75 3M14.25 3.75l5.25 13.5-3.75 3"],
]);

export const ExtrudeIcon = defineIcon("ExtrudeIcon", [
  ["a", "M4.5 17.25l7.5-3 7.5 3-7.5 3z"],
  ["p", "M4.5 17.25l7.5-3 7.5 3-7.5 3z"],
  ["p", "M12 14.25V5.25"],
  ["f", head(12, 3.75, -90)],
]);

export const PresspullIcon = defineIcon("PresspullIcon", [
  ["p", "M4.5 9.75h15v10.5h-15z"],
  ["a", "M4.5 9.75h15v3h-15z"],
  ["p", "M12 7.5V3.75M8.25 6h-.75M16.5 6h-.75"],
  ["f", head(12, 9, 90)],
]);

export const RevolveIcon = defineIcon("RevolveIcon", [
  ["s", "M12 3.75v16.5"],
  ["p", "M12 6.75c3 0 6.75 1.5 6.75 4.5s-1.5 5.25-3.75 6"],
  ["p", "M5.25 11.25c0-3 3-4.5 6.75-4.5"],
  ["f", head(14.25, 17.5, 160)],
]);

export const SweepIcon = defineIcon("SweepIcon", [
  ["p", "M6.75 17.25C6.75 9 14 6.75 20.25 6.75"],
  ["c", 6.75, 17.25, 3],
  ["g", "M17.25 6.75a3 3 0 1 0 6 0"],
]);

export const LoftIcon = defineIcon("LoftIcon", [
  ["p", "M6.75 5.25c0-.83 2.35-1.5 5.25-1.5s5.25.67 5.25 1.5-2.35 1.5-5.25 1.5-5.25-.67-5.25-1.5z"],
  ["p", "M3.75 17.25h16.5v3H3.75z"],
  ["p", "M6.75 5.25L3.75 17.25M17.25 5.25l3 12"],
]);

export const ConvertSolidIcon = defineIcon("ConvertSolidIcon", [
  ["p", "M3.75 10.5h7.5v7.5h-7.5z"],
  ["p", "M14.25 7.5l4.5-2.25 0 9-4.5 3zM14.25 7.5v9.75"],
  ["p", "M6 6h6"],
  ["f", head(13.5, 6, 0)],
]);

export const WallElementIcon = defineIcon("WallElementIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 0.75],
  ["p", "M3.75 9.75h16.5M3.75 14.25h16.5M9.75 5.25v4.5M15 9.75v4.5M9.75 14.25v4.5"],
]);

export const FloorElementIcon = defineIcon("FloorElementIcon", [
  ["p", "M3.75 14.25L12 9.75l8.25 4.5L12 18.75z"],
  ["a", "M3.75 14.25L12 9.75l8.25 4.5L12 18.75z"],
  ["p", "M3.75 14.25v2.25L12 21l8.25-4.5v-2.25M12 18.75V21M7.8 12l8.4 4.5"],
]);

export const CeilingElementIcon = defineIcon("CeilingElementIcon", [
  ["p", "M3.75 5.25h16.5v3H3.75z"],
  ["a", "M3.75 5.25h16.5v3H3.75z"],
  ["p", "M5.25 8.25v12M18.75 8.25v12"],
  ["p", "M12 8.25v3.75M9.75 14.25h4.5L12 12z"],
]);

export const RoofElementIcon = defineIcon("RoofElementIcon", [
  ["p", "M2.75 12L12 4.5l9.25 7.5"],
  ["p", "M5.25 10.5v9.75h13.5V10.5"],
  ["a", "M2.75 12L12 4.5l9.25 7.5z"],
]);

export const StairElementIcon = defineIcon("StairElementIcon", [
  ["p", "M3.75 20.25h4.5V15.75h4.5V11.25h4.5V6.75h3"],
  ["p", "M3.75 20.25v-4.5M20.25 6.75v13.5H8.25"],
]);

export const RailingElementIcon = defineIcon("RailingElementIcon", [
  ["p", "M3.75 7.5h16.5M3.75 19.5h16.5"],
  ["p", "M5.25 7.5v12M9.75 7.5v12M14.25 7.5v12M18.75 7.5v12"],
]);

export const ColumnElementIcon = defineIcon("ColumnElementIcon", [
  ["r", 8.25, 3.75, 7.5, 3, 0.5],
  ["p", "M9.75 6.75v10.5M14.25 6.75v10.5"],
  ["r", 6.75, 17.25, 10.5, 3, 0.5],
]);

export const BeamElementIcon = defineIcon("BeamElementIcon", [
  ["p", "M3.75 6.75h16.5M3.75 17.25h16.5M10.5 6.75v10.5M13.5 6.75v10.5"],
  ["p", "M3.75 9h16.5M3.75 15h16.5"],
]);

export const FootingElementIcon = defineIcon("FootingElementIcon", [
  ["p", "M9.75 3.75h4.5v9h-4.5z"],
  ["p", "M5.25 12.75h13.5v6H5.25z"],
  ["a", "M5.25 12.75h13.5v6H5.25z"],
  ["p", "M2.75 20.25h18.5"],
]);

export const DoorElementIcon = defineIcon("DoorElementIcon", [
  ["p", "M5.25 20.25V3.75h13.5v16.5"],
  ["p", "M5.25 3.75l9 3v13.5l-9 0"],
  ["d", 12, 12.75, 1],
  ["p", "M3 20.25h18"],
]);

export const WindowElementIcon = defineIcon("WindowElementIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 0.75],
  ["p", "M12 5.25v13.5M3.75 12h16.5"],
  ["p", "M3 21h18"],
]);

export const OpeningElementIcon = defineIcon("OpeningElementIcon", [
  ["p", "M3.75 20.25V3.75h16.5v16.5"],
  ["s", "M8.25 20.25V8.25h7.5v12"],
  ["p", "M3.75 20.25h4.5M15.75 20.25h4.5"],
]);

export const PipeElementIcon = defineIcon("PipeElementIcon", [
  ["p", "M3.75 7.5h9a4.5 4.5 0 0 1 4.5 4.5v8.25"],
  ["p", "M3.75 12h8.25a.75.75 0 0 1 .75.75v7.5"],
  ["p", "M3.75 6v7.5M11.25 20.25h7.5"],
]);

export const DuctElementIcon = defineIcon("DuctElementIcon", [
  ["p", "M3.75 8.25l4.5-3h12v10.5l-4.5 3h-12z"],
  ["p", "M3.75 8.25h12v10.5M15.75 8.25l4.5-3"],
]);

export const CableElementIcon = defineIcon("CableElementIcon", [
  ["p", "M5.25 3.75v4.5M9.75 3.75v4.5"],
  ["p", "M3.75 8.25h7.5v3a3.75 3.75 0 0 1-7.5 0z"],
  ["p", "M7.5 15v1.5c0 2 1.6 3.75 3.75 3.75S15 18.5 15 16.5V9c0-2.1 1.3-3.75 3-3.75h2.25"],
]);

export const ScheduleIcon = defineIcon("ScheduleIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 1.5],
  ["p", "M3.75 9h16.5M3.75 14.25h16.5M10.5 9v11.25"],
  ["d", 7, 6.4, 1],
]);

export const LevelsIcon = defineIcon("LevelsIcon", [
  ["p", "M3.75 6.75h12M3.75 12h12M3.75 17.25h12"],
  ["f", head(17.25, 6.75, 180, 3.5, 2)],
  ["p", "M18 6.75h2.25M18 12h2.25M18 17.25h2.25"],
]);

export const FurnitureIcon = defineIcon("FurnitureIcon", [
  ["p", "M5.25 12V8.25a2.25 2.25 0 0 1 2.25-2.25h9a2.25 2.25 0 0 1 2.25 2.25V12"],
  ["p", "M3.75 12a1.5 1.5 0 0 1 3 0v2.25h10.5V12a1.5 1.5 0 0 1 3 0v5.25H3.75z"],
  ["p", "M6 17.25v2.25M18 17.25v2.25"],
]);

export const LightBulbIcon = defineIcon("LightBulbIcon", [
  ["p", "M8.25 14.25a6 6 0 1 1 7.5 0c-.9.75-1.5 1.5-1.5 2.25h-4.5c0-.75-.6-1.5-1.5-2.25z"],
  ["p", "M9.75 18.75h4.5M10.5 21h3"],
]);

export const CameraIcon = defineIcon("CameraIcon", [
  ["p", "M3.75 8.25h3l1.5-2.25h7.5l1.5 2.25h3v10.5H3.75z"],
  ["c", 12, 13.5, 3.75],
]);

export const CameraAimIcon = defineIcon("CameraAimIcon", [
  ["p", "M3.75 9h9v7.5h-9zM12.75 12.75l4.5-3v6z"],
  ["c", 19.5, 5.25, 1.5],
  ["s", "M14.25 9.75L18 6.75"],
]);

export const MaterialIcon = defineIcon("MaterialIcon", [
  ["c", 12, 12, 8.25],
  ["a", "M12 3.75a8.25 8.25 0 0 1 8.25 8.25A8.25 8.25 0 0 1 12 20.25c2.5-2 4-5 4-8.25s-1.5-6.25-4-8.25z"],
  ["d", 9, 9, 1.25],
]);

export const ImportThreeIcon = defineIcon("ImportThreeIcon", [
  ["p", "M12 3.75L19.5 8v3M4.5 8v8.25l7.5 4 2.250-1.2M4.5 8L12 3.75M4.5 8l7.5 4.25L19.5 8M12 12.25v8"],
  ["p", "M21 17.25h-5.25"],
  ["f", head(15, 17.25, 180)],
]);

export const ExportThreeIcon = defineIcon("ExportThreeIcon", [
  ["p", "M12 3.75L19.5 8v3M4.5 8v8.25l7.5 4 2.250-1.2M4.5 8L12 3.75M4.5 8l7.5 4.25L19.5 8M12 12.25v8"],
  ["p", "M15 17.25h5.25"],
  ["f", head(21, 17.25, 0)],
]);

export const FromPlanIcon = defineIcon("FromPlanIcon", [
  ["p", "M3.75 4.5h9v7.5h-9zM8.25 4.5v3.75h4.5"],
  ["p", "M14.25 9.75l5.25 3v6L14.25 21l-5.25-2.250v-6zM9 12.750l5.25 3L19.5 12.750M14.25 15.750V21"],
]);

export const RenderIcon = defineIcon("RenderIcon", [
  ["r", 3.75, 4.5, 16.5, 15, 1.5],
  ["c", 8.25, 9, 1.5],
  ["p", "M3.75 16.5l5.25-4.5 3 2.25 3.75-4.5 4.5 5.25"],
]);

export const WalkIcon = defineIcon("WalkIcon", [
  ["c", 13.5, 4.5, 1.75],
  [
    "p",
    "M13.5 8.25l-3 1.5-1.5 3.75M13.5 8.25l1.5 4.5 3 1.5M12.750 13.500l-1.5 2.250-3 4.5M12.750 13.500l2.250 2.250.75 4.5",
  ],
]);

export const SectionIcon = defineIcon("SectionIcon", [
  ["p", "M3.75 9l8.25-4.5L20.25 9v9L12 21.750 3.750 18z"],
  ["p", "M2.25 13.500h19.5"],
  ["a", "M3.75 13.500h16.500v4.500L12 21.750 3.750 18z"],
]);

export const VisibilityIcon = defineIcon("VisibilityIcon", [
  ["p", "M2.75 12S6 5.25 12 5.25 21.25 12 21.25 12 18 18.75 12 18.75 2.750 12 2.750 12z"],
  ["c", 12, 12, 3],
]);

export const HollowIcon = defineIcon("HollowIcon", [
  ["p", CUBE],
  ["p", "M4.5 8l7.5 4.25L19.5 8M12 12.25v8"],
  ["s", "M7.5 9.75v5.5l4.5 2.5 4.5-2.5v-5.5"],
]);

export const SliceIcon = defineIcon("SliceIcon", [
  ["p", "M4.5 6h7.5v12H4.5zM15 6h4.5v12H15"],
  ["s", "M13.5 2.750v18.500"],
]);

export const ClashIcon = defineIcon("ClashIcon", [
  ["r", 3.75, 3.75, 11.25, 11.25, 1],
  ["r", 9, 9, 11.25, 11.25, 1],
  ["a", "M9 9h6v6H9z"],
]);

export const MoveThreeIcon = defineIcon("MoveThreeIcon", [
  ["p", "M12 13.500V6M12 13.500l6.75 3.750M12 13.500l-6.75 3.750"],
  ["f", head(12, 3.75, -90)],
  ["f", head(20.25, 18, 29)],
  ["f", head(3.75, 18, 151)],
]);

export const RotateThreeIcon = defineIcon("RotateThreeIcon", [
  [
    "p",
    "M19.500 9.750c-1.500-2-4.200-3-7.500-3-4.500 0-8.250 2.250-8.250 5.250s3.750 5.250 8.250 5.250 8.250-2.250 8.250-5.250",
  ],
  ["f", head(20.25, 10.5, 70)],
  ["p", "M12 3v18"],
]);

export const ScaleThreeIcon = defineIcon("ScaleThreeIcon", [
  ["p", "M3.75 14.250h6v6h-6z"],
  ["s", "M3.750 3.750h16.500v16.500H9.750"],
  ["p", "M10.500 13.500l6-6"],
  ["f", head(17.25, 6.75, -45)],
]);

export const AlignThreeIcon = defineIcon("AlignThreeIcon", [
  ["p", "M3.750 20.250h16.500"],
  ["r", 5.25, 9, 5.25, 11.25, 0.5],
  ["r", 13.5, 13.5, 5.25, 6.75, 0.5],
  ["s", "M3.750 6h16.500"],
]);

export const MirrorThreeIcon = defineIcon("MirrorThreeIcon", [
  ["s", "M12 3v18"],
  ["p", "M9 7.500l-5.250 3v6L9 18.750z"],
  ["g", "M15 7.500l5.250 3v6L15 18.750z"],
]);

export const ArrayThreeIcon = defineIcon("ArrayThreeIcon", [
  ["r", 3.75, 12.75, 6, 6, 0.5],
  ["r", 11.25, 12.75, 6, 6, 0.5],
  ["r", 7.5, 5.25, 6, 6, 0.5],
  ["r", 15, 5.25, 6, 6, 0.5],
]);

export const RaiseIcon = defineIcon("RaiseIcon", [
  ["p", "M4.500 14.250h15v6h-15zM12 11.250V6"],
  ["f", head(12, 3.75, -90)],
]);

export const LowerIcon = defineIcon("LowerIcon", [
  ["p", "M4.500 3.750h15v6h-15zM12 12.750V18"],
  ["f", head(12, 20.25, 90)],
]);

export const ElevateIcon = defineIcon("ElevateIcon", [
  ["p", "M3.750 20.250h16.500"],
  ["r", 9, 5.25, 9, 7.5, 0.5],
  ["p", "M6 5.250v12.750M4.500 5.250h3M4.500 18h3"],
]);

export const PlaceOnIcon = defineIcon("PlaceOnIcon", [
  ["r", 4.5, 13.5, 15, 6.75, 0.75],
  ["r", 8.25, 3.75, 7.5, 6, 0.75],
  ["p", "M12 10.500v2"],
]);

export const MeasureThreeIcon = defineIcon("MeasureThreeIcon", [
  ["p", "M3.750 16.500l12.750-12.750 4.500 4.500L8.250 21z"],
  ["p", "M6.750 13.500l1.500 1.500M9.750 10.500l2.250 2.250M12.750 7.500l1.500 1.500"],
]);

export const ViewFlatIcon = defineIcon("ViewFlatIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 0.75],
  ["p", "M3.750 11.250h9v9M12.750 3.750v4.500"],
]);

export const SplitViewIcon = defineIcon("SplitViewIcon", [
  ["r", 3.75, 4.5, 16.5, 15, 0.75],
  ["p", "M12 4.500v15"],
  ["p", "M3.750 13.500h4.500v6"],
  ["p", "M16.125 9l2.250 1.250v3l-2.250 1.250l-2.250-1.250v-3z"],
]);

export const SwapSidesIcon = defineIcon("SwapSidesIcon", [
  ["p", "M4.500 8.250h14.250M15.750 5.250l3 3-3 3"],
  ["p", "M19.500 15.750h-14.250M8.250 12.750l-3 3 3 3"],
]);

export const HomeViewIcon = defineIcon("HomeViewIcon", [
  ["p", "M3.750 11.250L12 4.500l8.250 6.750"],
  ["p", "M6 10.500v9h12v-9"],
  ["p", "M10.500 19.500v-4.500h3v4.500"],
]);

export const FitViewIcon = defineIcon("FitViewIcon", [
  [
    "p",
    "M3.750 8.250v-4.500h4.500M15.750 3.750h4.500v4.500M20.250 15.750v4.500h-4.500M8.250 20.250h-4.500v-4.500",
  ],
  ["p", "M12 8.250l3.750 2v3.500l-3.750 2-3.750-2v-3.500zM8.250 10.250l3.750 2 3.750-2M12 12.250v3.500"],
]);

export const PerspectiveIcon = defineIcon("PerspectiveIcon", [
  ["p", "M3.750 4.500h16.500l-4.500 15h-7.500z"],
  ["s", "M12 4.500v15M5.750 11.250h12.500"],
]);

export const StyleIcon = defineIcon("StyleIcon", [
  ["c", 12, 12, 8.25],
  ["a", "M12 3.750a8.250 8.250 0 0 1 0 16.500z"],
  ["p", "M12 3.750v16.500"],
]);

/* The modes of the 3D view, from the lightest: the same solid as lines, as a volume, with a material, in the light. */

export const WireframeModeIcon = defineIcon("WireframeModeIcon", [
  ["p", CUBE],
  ["p", CUBE_EDGES],
  ["h", "M4.5 16.250l7.500-4.250 7.500 4.250M12 3.750v8.250"],
]);

export const SolidModeIcon = defineIcon("SolidModeIcon", [
  ["f", "M12 3.75L19.5 8 12 12.25 4.5 8z"],
  ["a", "M4.500 8l7.500 4.250v8l-7.500-4z"],
  ["p", CUBE],
  ["p", CUBE_EDGES],
]);

export const MaterialsModeIcon = defineIcon("MaterialsModeIcon", [
  ["p", CUBE],
  ["p", CUBE_EDGES],
  ["h", "M4.500 12.125l7.500 4.250M8.250 10.125v4M10.500 15.500v3.750M7.500 5.875v0"],
  ["a", "M12 12.250l7.500-4.250v8.250l-7.500 4z"],
  ["h", "M8.250 5.875l7.500 4.250"],
]);

export const RenderedModeIcon = defineIcon("RenderedModeIcon", [
  ["p", "M20.250 12a8.250 8.250 0 1 1-8.250-8.250"],
  ["a", "M12 20.250a8.250 8.250 0 0 0 8.250-8.250c-4 3-9 3.500-13.500-6.250A8.250 8.250 0 0 0 12 20.250z"],
  ["f", "M18 2.250l1.125 2.625L21.750 6l-2.625 1.125L18 9.750l-1.125-2.625L14.250 6l2.625-1.125z"],
]);

export const SunPathIcon = defineIcon("SunPathIcon", [
  ["p", "M3 18.750h18"],
  ["p", "M4.500 18.750a7.500 7.500 0 0 1 15 0"],
  ["d", 12, 7.5, 2.25],
  ["s", "M5.250 9.750l2.250 2M18.750 9.750l-2.250 2"],
]);

export const WarningListIcon = defineIcon("WarningListIcon", [
  ["p", "M12 4.500l8.250 14.250H3.750z"],
  ["p", "M12 10.500v3.750"],
  ["d", 12, 16.5, 1],
]);

export const PictureColourIcon = defineIcon("PictureColourIcon", [
  ["p", "M3.75 6.75h7.500M15.750 6.750h4.500M3.750 12h2.250M10.500 12h9.750M3.750 17.250h9M17.250 17.250h3"],
  ["c", 13.5, 6.75, 2.25],
  ["c", 8.25, 12, 2.25],
  ["d", 15, 17.25, 2.25],
]);

export const TourIcon = defineIcon("TourIcon", [
  ["p", "M3.75 5.25h8.250v6H3.750zM12 8.250l4.500-2.250v4.500z"],
  ["s", "M7.500 14.250v2.250a2.250 2.250 0 0 0 2.250 2.250h6.750"],
  ["c", 18.75, 18.75, 2],
  ["d", 7.5, 13.5, 1],
]);

export const PlayIcon = defineIcon("PlayIcon", [["p", "M7.500 5.250l11.250 6.750-11.250 6.750z"]]);

export const PauseIcon = defineIcon("PauseIcon", [
  ["p", "M7.500 5.250h3v13.500h-3zM13.500 5.250h3v13.500h-3z"],
]);

export const RecordIcon = defineIcon("RecordIcon", [
  ["c", 12, 12, 7.5],
  ["d", 12, 12, 3.5],
]);
