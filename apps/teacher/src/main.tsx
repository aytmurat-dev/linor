import "./styles.css";
import { ErrorBoundary } from "@linor/ui-kit";
import { createRoot } from "react-dom/client";
import { viewedPc } from "./api";
import { App } from "./App";
import { ViewPage } from "./pages/ViewPage";

const root = document.getElementById("root");
const viewed = viewedPc();
if (root) {
  createRoot(root).render(
    <ErrorBoundary>{viewed === undefined ? <App /> : <ViewPage agentPk={viewed} />}</ErrorBoundary>,
  );
}
