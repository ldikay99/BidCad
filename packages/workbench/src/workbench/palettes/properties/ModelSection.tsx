import { ModelProperties } from "./ModelProperties.tsx";
import { useModelObjects } from "./useModelObjects.ts";

/** The 3D properties of the selection, when it holds 3D objects. Loaded when something is first selected. */
export default function ModelSection() {
  const data = useModelObjects();
  return data === null ? null : (
    <ModelProperties key={data.objects.map((o) => o.handle).join()} data={data} />
  );
}
