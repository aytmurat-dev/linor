import { TileCanvas } from "@linor/ui-kit";
import { demoSource, refreshDemo } from "../api";

/** The teacher's screen. */
export function DemoView() {
  return (
    <main className="h-full bg-black">
      <TileCanvas source={demoSource} onNeedRefresh={refreshDemo} />
    </main>
  );
}
