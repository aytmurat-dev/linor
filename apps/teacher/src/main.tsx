import "./styles.css";
import { ErrorBoundary } from "@linor/ui-kit";
import { createRoot } from "react-dom/client";
import { startFailure, viewedPc } from "./api";
import { App } from "./App";
import { StartFailed } from "./pages/StartFailed";
import { ViewPage } from "./pages/ViewPage";

const root = document.getElementById("root");
const viewed = viewedPc();

const show = (page: React.ReactNode) =>
  root && createRoot(root).render(<ErrorBoundary text="common.crashed_teacher">{page}</ErrorBoundary>);

if (viewed) show(<ViewPage first={viewed.agentPk} control={viewed.control} />);
else
  startFailure().then(
    (failure) => show(failure ? <StartFailed failure={failure} /> : <App />),
    () => show(<App />),
  );
