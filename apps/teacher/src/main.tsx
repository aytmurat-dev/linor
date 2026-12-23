import "./styles.css";
import { createRoot } from "react-dom/client";
import { viewedPc } from "./api";
import { App } from "./App";
import { ViewPage } from "./pages/ViewPage";

const root = document.getElementById("root");
const viewed = viewedPc();
if (root) createRoot(root).render(viewed === undefined ? <App /> : <ViewPage agentPk={viewed} />);
